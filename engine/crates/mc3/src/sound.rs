//! Game audio: the car engine sound (traced model in `engine_sound.rs`), tyre skids, impacts and music streams.
//! Assets come from `mc3de audio` (default folder: `<scene dir>/audio`).
//!
//! The engine-sound mixing is ported from the game. Its inputs (engine RPM, gear, load) come from the car
//! simulation; without one (the offline checks) `InterimDrivetrain` couples the engine to the road speed.

use mc3_assets::fs::OnDisk as _;
use crate::carsim::engine::{Engine, RAD_TO_RPM};
use crate::carsim::transmission::Transmission;
use crate::carsim::tune::{CarPhysics, CarTune};
use crate::engine_sound::{self, DriveState, EngineVoiceSet, VehicleAudio, VehicleEngineSound};
use crate::impact_sound::{ImpactAudio, ImpactSound};
use crate::stream_slot::{Gate, MUSIC, StreamSlot, StreamVoice, WALLA};
use crate::wheel_sound::{WheelAudio, WheelInput, WheelSound};
use anyhow::{Context, Result};
use mc3_audio::scream::{self, Event, Program, Sequencer};
use mc3_audio::{Adsr, Audio, Bank, Group, Sound, VoiceId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// The game's audio options (options 0x6E0398 +0x2D4.., the `game_volumes` setting; defaults from the reset
/// FUN_004BC790, audio.md "Audio options"), read when sounds are set up. A sound's volume getter FUN_00208678
/// multiplies by option[category] for its mixer group's category (< 4): 0 SFX, 1 Voice, 2 Music, 3 Player Vehicle.
/// FUN_00205EE0 gives "Player Car" and "Player Car Impact" category 3, "Speech" 1, "Music" 2 and every other group 0.
fn option_sfx() -> f32 {
    crate::settings::game_volume(0)
}

fn option_voice() -> f32 {
    crate::settings::game_volume(1)
}

fn option_music() -> f32 {
    crate::settings::game_volume(2)
}

fn option_player_vehicle() -> f32 {
    crate::settings::game_volume(3)
}

/// "Player Car" mixer group volume (tune/audio/volumegroup.mix, FUN_00205ee0 slot +0x18) × the Player Vehicle
/// option (category 3).
fn player_car_group_volume() -> f32 {
    0.87 * option_player_vehicle()
}

/// "Opponent Car" mixer group volume (`OpponentCar.Volume` 0.78, manager slot +0x1C, mix group 3) × the SFX option
/// (category 0): the vehicle audio setup FUN_002CFB40 gets this group for every car but the player's (0x50C7E0).
fn opponent_car_group_volume() -> f32 {
    0.78 * option_sfx()
}

/// A bank plus its `.td` name table.
struct NamedBank {
    bank: Bank,
    names: HashMap<String, usize>,
    /// The `.td` entries' flag (+0x10, FUN_0044AA28), by name.
    flags: HashMap<String, bool>,
    /// Grain programs by sound index, shared by every play (random-play / play-cycle state lives in the program).
    programs: HashMap<usize, Arc<Program>>,
}

/// SCREAM sequencer ticks elapsed (240 per second, [`scream::TICK_RATE`]), advanced by [`GameAudio::update`].
static SCREAM_TICKS: AtomicU64 = AtomicU64::new(0);

fn scream_now() -> u64 {
    SCREAM_TICKS.load(Ordering::Relaxed)
}

impl NamedBank {
    fn load(root: &Path, name: &str) -> Result<NamedBank> {
        let lower = name.to_lowercase();
        let td = mc3_assets::overlay::read_to_string(root.join("engines").join(format!("{lower}.td"))).with_context(|| format!("{lower}.td"))?;
        let bank = Bank::load(root.join("banks").join(format!("{lower}.mc3bank")))?;
        // TD_FILE 3.0 / NUMSOUNDS n / then per sound: NAME, sound index, flag (FUN_004481c0)
        let tokens: Vec<&str> = td.split_whitespace().collect();
        let start = tokens.iter().position(|t| *t == "NUMSOUNDS").map(|i| i + 2).unwrap_or(tokens.len());
        let mut names = HashMap::new();
        let mut flags = HashMap::new();
        for chunk in tokens[start..].chunks(3) {
            if let [label, index, flag] = chunk {
                if let Ok(i) = index.parse::<usize>() {
                    names.insert(label.to_uppercase(), i);
                    flags.insert(label.to_uppercase(), *flag != "0");
                }
            }
        }
        Ok(NamedBank { bank, names, flags, programs: HashMap::new() })
    }
}

/// Banks loaded on demand, by name.
struct Banks {
    root: PathBuf,
    map: HashMap<String, Option<NamedBank>>,
    /// The city's bank suffix ("a", "d", "s", "t"): "Surfaces_MC3" loads as "Surfaces_MC3_<city>" (FUN_00207E54:
    /// sprintf "%s_%s" with the city table's name; the "%s_LM" variant of FUN_00207C30 is not traced and unused).
    city: Option<String>,
}

impl Banks {
    fn new(root: &Path) -> Banks {
        match mc3_assets::overlay::read(root.join("scream_rand.bin")) {
            Ok(table) => scream::set_rand_table(&table),
            Err(e) => log::warn!("scream_rand.bin: {e} (re-export with `mc3de audio`)"),
        }
        Banks { root: root.to_path_buf(), map: HashMap::new(), city: None }
    }

    /// The tones of "Bank:SOUND" (or SOUND in `default_bank`).
    /// The named bank holding `full` (`bank:sound`, else in `default_bank`) and the sound's name.
    fn bank_of(&mut self, full: &str, default_bank: &str) -> (Option<&mut NamedBank>, String) {
        let (bank_name, sound_name) = full.split_once(':').unwrap_or((default_bank, full));
        let root = self.root.clone();
        let bank = self.map.entry(bank_name.to_lowercase()).or_insert_with(|| NamedBank::load(&root, bank_name).map_err(|e| log::warn!("bank {bank_name}: {e:#}")).ok());
        (bank.as_mut(), sound_name.to_uppercase())
    }

    /// The sound's tones, None when its bank does not name it (no warning: a prop type's state names many that
    /// its bank leaves out).
    fn find_tones(&mut self, full: &str, default_bank: &str) -> Option<ToneSet> {
        let (bank, name) = self.bank_of(full, default_bank);
        let b = bank?;
        let i = *b.names.get(&name)?;
        Some(build_tone_set(b, i, false, 0))
    }

    /// The sound's `.td` flag (FUN_0044AA28), false when not found.
    fn flagged(&mut self, full: &str, default_bank: &str) -> bool {
        let (bank, name) = self.bank_of(full, default_bank);
        bank.and_then(|b| b.flags.get(&name).copied()).unwrap_or(false)
    }

    fn tones(&mut self, full: &str, default_bank: &str) -> ToneSet {
        let (bank_name, sound_name) = full.split_once(':').unwrap_or((default_bank, full));
        let city_bank;
        let bank_name = match &self.city {
            Some(c) if bank_name.eq_ignore_ascii_case("Surfaces_MC3") => {
                city_bank = format!("{bank_name}_{c}");
                city_bank.as_str()
            }
            _ => bank_name,
        };
        let key = bank_name.to_lowercase();
        let root = self.root.clone();
        let bank = self.map.entry(key).or_insert_with(|| NamedBank::load(&root, bank_name).map_err(|e| log::warn!("bank {bank_name}: {e:#}")).ok());
        let set = bank.as_mut().and_then(|b| {
            let i = *b.names.get(&sound_name.to_uppercase())?;
            Some(build_tone_set(b, i, false, 0))
        });
        set.unwrap_or_else(|| {
            if !full.is_empty() {
                log::warn!("sound {full}: not found");
            }
            ToneSet { tones: Vec::new(), seq: None, mix: 2 }
        })
    }
}

/// Builds the voices of sound `index` of a bank. A sound whose program only starts its tones together is played as
/// those tones; any other runs the SCREAM grain sequencer (`sequenced`: always for child sounds, whose play volume
/// and pan come from the parent's grain).
fn build_tone_set(b: &mut NamedBank, index: usize, sequenced: bool, depth: u32) -> ToneSet {
    let Some(snd) = b.bank.sounds.get(index).cloned() else { return ToneSet { tones: Vec::new(), seq: None, mix: 2 } };
    if !sequenced && snd.is_simple() {
        let tones = snd
            .tones
            .iter()
            .filter_map(|t| {
                let sound = b.bank.samples.get(t.sample)?.clone();
                // SCREAM (SCREAM.IRX 0xE4A8) multiplies the sound, tone and play volumes (0-127 each)
                // linearly and adds their pans (degrees, 0 centre, 90 right) into its pan table; the
                // register conversion 0xEDD0 then squares each side (every bank sound is in volume group
                // 0, 12 or 13, below 15), so the output amplitude is the square of both.
                let scale = (snd.volume as f32 / 127.0 * t.volume as f32 / 127.0).powi(2);
                let pan = mc3_audio::pan_gains(t.pan as f32).map(|g| g * g.abs());
                let spu = mc3_audio::Spu { group: snd.group, reverb: t.reverb(), priority: t.priority };
                Some(ToneVoice { sound, scale, pan, pan_deg: t.pan, adsr: t.adsr, spu, voice: None })
            })
            .collect();
        return ToneSet { tones, seq: None, mix: 2 };
    }
    let program = b
        .programs
        .entry(index)
        .or_insert_with(|| Arc::new(Program::new(snd.grains.clone(), snd.tones.iter().map(|t| (t.volume, t.pan)).collect()).with_volume(snd.volume as i32)))
        .clone();
    let tones = snd.tones.iter().map(|t| SeqTone { sound: b.bank.samples.get(t.sample).cloned(), bend: (t.bend_down, t.bend_up), adsr: t.adsr, reverb: t.reverb(), priority: t.priority }).collect();
    // Child sounds (grain type 5), built once; a cycle of children stops at depth 4.
    let mut children: Vec<(usize, ToneSet)> = Vec::new();
    if depth < 4 {
        for g in snd.grains.iter().filter(|g| g.kind == 5 && g.child >= 0) {
            let c = g.child as usize;
            if !children.iter().any(|(k, _)| *k == c) {
                let child = build_tone_set(b, c, true, depth + 1);
                children.push((c, child));
            }
        }
    }
    let seq = Sequenced {
        group: snd.group,
        program,
        tones,
        sound_volume: snd.volume as f32 / 127.0,
        play_volume: 1.0,
        pan_offset: 0,
        children,
        state: None,
        last_tick: 0,
        voices: Vec::new(),
        level: (0.0, 0.0, 1.0),
    };
    ToneSet { tones: Vec::new(), seq: Some(Box::new(seq)), mix: 2 }
}

/// One tone of a sequenced sound: its waveform and pitch-bend ranges (semitones down, up).
struct SeqTone {
    sound: Option<Sound>,
    bend: (i32, i32),
    adsr: Adsr,
    /// The tone's reverb bit (+0x0E & 1).
    reverb: bool,
    /// Its stealing priority (+0x00).
    priority: i8,
}

/// A started tone of a sequenced sound.
struct SeqVoice {
    tone: usize,
    voice: VoiceId,
    /// The tone's resolved volume (0-127) and pan (degrees).
    volume: u8,
    pan: i32,
}

/// A sound run by the SCREAM grain sequencer (`mc3_audio::scream`).
struct Sequenced {
    /// The sound's group (record byte +1): the SPU2 voice range its tones take.
    group: i8,
    program: Arc<Program>,
    tones: Vec<SeqTone>,
    /// The bank sound's volume (0-1) and the play volume (0-1; a child's comes from its parent's grain).
    sound_volume: f32,
    play_volume: f32,
    /// Degrees added to every tone's pan (a child's pan from its parent's grain).
    pan_offset: i32,
    children: Vec<(usize, ToneSet)>,
    state: Option<Sequencer>,
    last_tick: u64,
    voices: Vec<SeqVoice>,
    /// The caller's last (volume, gain, pitch).
    level: (f32, f32, f32),
}

impl Sequenced {
    fn running(&self) -> bool {
        self.state.as_ref().is_some_and(|s| !s.finished())
    }

    fn kill(&mut self, audio: &Audio) {
        for v in self.voices.drain(..) {
            audio.stop(v.voice);
        }
        for (_, c) in &mut self.children {
            c.stop(audio);
        }
    }

    /// A sound stop (0xB068, not immediate): the on-stop section if the program has one, else the voices release.
    fn release(&mut self, audio: &Audio) {
        let mut ev = Vec::new();
        let alive = match &mut self.state {
            Some(s) if !s.finished() => s.stop(&self.program, &mut ev),
            _ => false,
        };
        self.handle(audio, &ev);
        if !alive {
            for v in self.voices.drain(..) {
                audio.key_off(v.voice);
            }
            self.state = None;
        }
        for (_, c) in &mut self.children {
            c.stop(audio);
        }
    }

    fn start(&mut self, audio: &Audio) {
        self.start_with(audio, [0; 4], 0);
    }

    fn start_with(&mut self, audio: &Audio, regs: [i8; 4], bend: i16) {
        self.kill(audio);
        let mut ev = Vec::new();
        self.state = Some(Sequencer::start_with(&self.program, regs, bend, &mut ev));
        self.last_tick = scream_now();
        self.handle(audio, &ev);
    }

    /// The tone's pitch factor for the sound's bend and LFO pitch modulation (0x5E1C → 0xE014).
    fn bend_pitch(&self, tone: usize) -> f32 {
        let (bend, pitch) = self.state.as_ref().map_or((0, 0), |s| (s.effective_bend(), s.modulation.pitch));
        let (down, up) = self.tones.get(tone).map_or((0, 0), |t| t.bend);
        scream::bend_factor(bend, down, up) * 2f32.powf(pitch as f32 / (128.0 * 12.0))
    }

    /// A voice's amplitude scale: sound, tone and play volumes multiplied and squared by SCREAM (as for plain tone
    /// sets); a volume LFO adds to the play volume (handler +0x30, in 0-127 units).
    fn voice_scale(&self, tone_volume: u8) -> f32 {
        let lfo = self.state.as_ref().map_or(0, |s| s.modulation.volume);
        let play = ((127.0 * self.play_volume).round() + lfo as f32).clamp(0.0, 127.0) / 127.0;
        (self.sound_volume * tone_volume as f32 / 127.0 * play).powi(2)
    }

    /// A voice's pan gains: the tone's pan + the parent grain's + a pan LFO's.
    fn voice_pan(&self, pan: i32) -> [f32; 2] {
        let lfo = self.state.as_ref().map_or(0, |s| s.modulation.pan);
        mc3_audio::pan_gains((pan + self.pan_offset + lfo) as f32).map(|g| g * g.abs())
    }

    /// Sets every voice's level from the caller's level and the sound's state; drops voices that ended.
    fn refresh(&mut self, audio: &Audio) {
        let (volume, gain, pitch) = self.level;
        let levels: Vec<(f32, f32, [f32; 2])> =
            self.voices.iter().map(|v| (ToneSet::amp(volume, gain, self.voice_scale(v.volume)), pitch * self.bend_pitch(v.tone), self.voice_pan(v.pan))).collect();
        let mut k = 0;
        self.voices.retain(|v| {
            let (a, p, g) = levels[k];
            k += 1;
            audio.set(v.voice, a, p, g)
        });
    }

    fn handle(&mut self, audio: &Audio, events: &[Event]) {
        let (volume, gain, pitch) = self.level;
        for e in events {
            match *e {
                Event::KeyOn { tone, volume: v, pan } => {
                    let Some((sound, adsr, reverb, priority)) = self.tones.get(tone).and_then(|t| Some((t.sound.clone()?, t.adsr, t.reverb, t.priority))) else { continue };
                    let amp = ToneSet::amp(volume, gain, self.voice_scale(v));
                    let spu = mc3_audio::Spu { group: self.group, reverb, priority };
                    let voice = audio.play_spu(&sound, Group::Effects, 2, amp, pitch * self.bend_pitch(tone), self.voice_pan(pan), Some(adsr), Some(spu));
                    self.voices.push(SeqVoice { tone, voice, volume: v, pan });
                }
                // Key-off (0xD744): the voices release on their own and no longer count as the sound's (+0x18 / +0x1C
                // cleared); kill (0xD8A4) stops them.
                Event::KeyOffAll => {
                    for v in self.voices.drain(..) {
                        audio.key_off(v.voice);
                    }
                }
                Event::KillAll => {
                    for v in self.voices.drain(..) {
                        audio.stop(v.voice);
                    }
                }
                Event::Bend(_) | Event::Modulate => self.refresh(audio),
                // A child (0x5300 → 0x3600 with flags 0x7C) plays at the grain's volume × the parent's handler volume
                // (+0x32 = parent +0x32 · +0x0C / 127, so the child's own record volume is not used), with the
                // parent's pan, bend and registers.
                Event::Child { sound, volume: cv, pan: _ } => {
                    let (offset, play, level, parent_volume) = (self.pan_offset, self.play_volume, self.level, self.sound_volume);
                    let (regs, bend) = self.state.as_ref().map_or(([0; 4], 0), |s| (s.regs, s.bend));
                    if let Some((_, c)) = self.children.iter_mut().find(|(k, _)| *k == sound) {
                        if let Some(cs) = &mut c.seq {
                            cs.sound_volume = parent_volume;
                            cs.play_volume = play * cv as f32 / 127.0;
                            cs.pan_offset = offset;
                            cs.level = level;
                            cs.start_with(audio, regs, bend);
                        }
                    }
                }
            }
        }
    }

    /// Runs the ticks due since the last call (at most one second's), then sets every voice's level.
    fn advance(&mut self, audio: &Audio, volume: f32, gain: f32, pitch: f32) {
        self.level = (volume, gain, pitch);
        let now = scream_now();
        let due = now.saturating_sub(self.last_tick).min(scream::TICK_RATE as u64);
        self.last_tick = now;
        let mut ev = Vec::new();
        for _ in 0..due {
            if !self.running() {
                break;
            }
            self.voices.retain(|v| audio.is_playing(v.voice));
            let active = !self.voices.is_empty() || self.children.iter().any(|(_, c)| c.playing(audio));
            ev.clear();
            if let Some(s) = &mut self.state {
                s.tick(&self.program, active, &mut ev);
            }
            self.handle(audio, &ev);
        }
        self.refresh(audio);
        for (_, c) in &mut self.children {
            c.update(audio, volume, gain, pitch);
        }
    }

    fn playing(&self, audio: &Audio) -> bool {
        self.running() || self.voices.iter().any(|v| audio.is_playing(v.voice)) || self.children.iter().any(|(_, c)| c.playing(audio))
    }
}

thread_local! {
    /// The pan (degrees) the plays issued now carry: the listener-relative pan of the source being updated
    /// (FUN_003C8838 sends trunc(p · 90), +360 below 0), 0 for unpositioned sounds.
    static PLAY_PAN: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

fn play_pan() -> i32 {
    PLAY_PAN.with(|c| c.get())
}

/// FUN_0044B270's pan value for mode 0 (the only mode any voice uses: no code sets voice +0x70's low bits):
/// u = (source − the pan origin +0x24) / the distance from the distance origin +0x30, p = u · the listener's x row
/// (−1 left … 1 right), folded to 2 − p when the source is behind (u.z·r.x − u.x·r.z > 0), so 1 … 3 runs right …
/// behind … left; 0 within 1e-6 of the distance origin.
pub fn listener_pan(pan_origin: glam::Vec3, distance_origin: glam::Vec3, right: glam::Vec3, source: glam::Vec3) -> f32 {
    let len = (source - distance_origin).length();
    if len <= 1e-6 {
        return 0.0;
    }
    let u = (source - pan_origin) / len;
    let p = u.dot(right);
    if 0.0 < u.z * right.x - u.x * right.z { 2.0 - p } else { p }
}

/// FUN_003C8838: the play pan in degrees, trunc(p · 90) (+360 when p < 0).
pub fn play_pan_degrees(p: f32) -> i32 {
    let d = (p * 90.0) as i32;
    if p < 0.0 { d + 360 } else { d }
}

/// A SCREAM sound as mixer voices: the tones it starts together, or (`seq`) its grain program run by the sequencer.
struct ToneSet {
    tones: Vec<ToneVoice>,
    seq: Option<Box<Sequenced>>,
    /// The mix group the voices play in (audio.md "Mix events"; 2 `Player Car` unless set).
    mix: u8,
}

impl ToneSet {
    /// Amplitude for a voice volume v = voice volume (clamped to [0, 1], FUN_0044a638) · attenuation · group
    /// volume: the EE sends (√v − 1)·5000, SNDSCRM rescales it to the play volume 127·√v, and SCREAM squares the
    /// voice volume (0xEDD0), so the amplitude is linear in v (times the squared sound / tone scale).
    fn amp(volume: f32, gain: f32, scale: f32) -> f32 {
        (volume.clamp(0.0, 1.0) * gain).max(0.0) * scale
    }

    fn playing(&self, audio: &Audio) -> bool {
        if let Some(s) = &self.seq {
            return s.playing(audio);
        }
        self.tones.iter().any(|t| t.voice.is_some_and(|v| audio.is_playing(v)))
    }

    /// Updates the voices, starting the sound again once none of them plays (a sequenced sound restarts its program once
    /// it ended). A tone whose SPU voice another sound took stays silent until then, as in SCREAM.
    fn drive(&mut self, audio: &Audio, volume: f32, gain: f32, pitch: f32) {
        if let Some(s) = &mut self.seq {
            s.level = (volume, gain, pitch);
            if !s.playing(audio) {
                // The play's pan base is the EE pan (SNDSCRM 0x4002).
                s.pan_offset = play_pan();
                s.start(audio);
            }
            s.advance(audio, volume, gain, pitch);
            return;
        }
        let mut playing = false;
        for t in &mut self.tones {
            if let Some(v) = t.voice {
                playing |= audio.set(v, Self::amp(volume, gain, t.scale), pitch, t.pan);
            }
        }
        if playing {
            return;
        }
        for t in &mut self.tones {
            let amp = Self::amp(volume, gain, t.scale);
            t.pan = mc3_audio::pan_gains((t.pan_deg + play_pan()) as f32).map(|g| g * g.abs());
            t.voice = Some(audio.play_spu(&t.sound, Group::Effects, self.mix, amp, pitch, t.pan, Some(t.adsr), Some(t.spu)));
        }
    }

    /// Re-sends the play pan (FUN_0044B270's flag 4 → FUN_0044A738) to the voices: the tones' pans from the current
    /// play pan, a sequenced sound's pan base.
    fn repan(&mut self) {
        let p = play_pan();
        for t in &mut self.tones {
            t.pan = mc3_audio::pan_gains((t.pan_deg + p) as f32).map(|g| g * g.abs());
        }
        if let Some(s) = &mut self.seq {
            s.pan_offset = p;
        }
    }

    /// Updates playing voices only (a sequenced sound keeps running its program).
    fn update(&mut self, audio: &Audio, volume: f32, gain: f32, pitch: f32) {
        if let Some(s) = &mut self.seq {
            if s.playing(audio) {
                s.advance(audio, volume, gain, pitch);
            }
            return;
        }
        for t in &mut self.tones {
            if let Some(v) = t.voice {
                if !audio.set(v, Self::amp(volume, gain, t.scale), pitch, t.pan) {
                    t.voice = None;
                }
            }
        }
    }

    /// Stops the sound as SCREAM's stop does (0xB068, not immediate): voices key off into their ADSR release (and
    /// keep sounding untracked); a sequenced sound first runs its on-stop section.
    fn stop(&mut self, audio: &Audio) {
        if let Some(s) = &mut self.seq {
            s.release(audio);
            return;
        }
        for t in &mut self.tones {
            if let Some(v) = t.voice.take() {
                audio.key_off(v);
            }
        }
    }

    /// Stops at once (an immediate stop: 0xD8A4).
    #[allow(dead_code)]
    fn kill(&mut self, audio: &Audio) {
        if let Some(s) = &mut self.seq {
            s.kill(audio);
            s.state = None;
        }
        for t in &mut self.tones {
            if let Some(v) = t.voice.take() {
                audio.stop(v);
            }
        }
    }
}

/// One playing tone of a sample: the mixer voice and its SCREAM sound/tone volume and pan.
struct ToneVoice {
    sound: Sound,
    scale: f32,
    /// The gains it plays at: the tone's pan plus the play pan at its start (bank sounds keep their start pan:
    /// SNDSCRM's pan update 0x400C is a no-op entry, audio.md "Positional voices").
    pan: [f32; 2],
    /// The tone's own pan (degrees).
    pan_deg: i32,
    /// The SPU2 envelope it keys on with (tone +0x0A / +0x0C).
    adsr: Adsr,
    /// Its sound's voice range and the tone's reverb bit.
    spu: mc3_audio::Spu,
    voice: Option<VoiceId>,
}

/// Mixer voices for one engine-audio object (Engine or Exhaust): per sample, the tones of its bank sound.
struct SetVoices {
    samples: Vec<ToneSet>,
}

impl SetVoices {
    fn new(set: &EngineVoiceSet, banks: &mut Banks) -> SetVoices {
        SetVoices { samples: set.data.samples.iter().map(|s| banks.tones(&s.name, &set.data.bank)).collect() }
    }

    /// FUN_0056ed58 + voice update: start/stop at the 0.005 threshold, then volume (sent as √v and squared again
    /// by SCREAM, so the amplitude is linear in v; `ToneSet::amp`) and pitch (× Doppler).
    fn apply(&mut self, audio: &Audio, set: &EngineVoiceSet, gain: f32, doppler: f32) {
        for (tones, mix) in self.samples.iter_mut().zip(&set.mix) {
            if 0.005 < mix.volume {
                tones.drive(audio, mix.volume, gain, mix.pitch * doppler);
            } else {
                tones.stop(audio);
            }
        }
    }
}

/// Sound inputs from the ported engine and transmission (carsim) with the car's own tune. Interim until the
/// drivetrain solver and tyres are ported (GU-03): the engine is coupled straight to the road speed through the gear
/// ratio, and the wheels are assumed gripping and grounded for the automatic gearbox.
struct InterimDrivetrain {
    engine: Engine,
    trans: Transmission,
    pub gear: usize,
    pub rpm: f32,
    radius: f32,
}


impl InterimDrivetrain {
    fn new(tune: &CarTune) -> InterimDrivetrain {
        let engine = Engine::new(tune.engine.clone());
        // The ratios use the first wheel's radius (FUN_00266CD8 → wheel +0x10C, from WheelFront +0x04).
        let radius = tune.wheel_front.radius;
        let trans = Transmission::new(tune.trans.clone(), &engine, Some(radius));
        InterimDrivetrain { rpm: engine.rpm(), gear: 2, engine, trans, radius }
    }

    fn update(&mut self, speed: f32, throttle: f32, dt: f32) -> DriveState {
        let e = &mut self.engine;
        // Engine shift handling (FUN_00262AF0): a shift request starts the GCL timer (×0.25 for a downshift); the
        // throttle is GearChangeThrottle until it ends, then the request clears.
        e.throttle = throttle;
        if self.trans.shift_request != 0 && !e.shifting {
            e.shift_timer = if self.trans.shift_request < 1 { e.tune.gcl * 0.25 } else { e.tune.gcl };
            e.shifting = true;
        }
        if e.shifting {
            if 0.0 < e.shift_timer {
                e.shift_timer = (e.shift_timer - dt).max(0.0);
                e.throttle = e.tune.gear_change_throttle;
            }
            if e.shift_timer == 0.0 {
                e.shifting = false;
                self.trans.request(0);
            }
        }
        e.update_torque();
        // Interim coupling (GU-03): ω = |road ω · ratio|, at least ωidle + (ωengage − ωidle)·throttle (drivetrain step 9),
        // approached at torque_opt / AngInertia per second (FUN_00261BA0).
        let ratio = self.trans.ratio();
        let wheel_omega = speed.abs() / self.radius;
        let floor = e.omega_idle + (e.omega_engage - e.omega_idle) * e.throttle;
        let target = (wheel_omega * ratio).abs().clamp(e.omega_idle * 0.5, e.omega_max).max(floor);
        let rate = e.torque_opt / e.tune.ang_inertia * dt;
        e.omega = if e.omega < target { (e.omega + rate).min(target) } else { (e.omega - rate).max(target) };
        e.finish(dt);
        let slips = [0.0f32; 4];
        let contacts = [true; 4];
        self.trans.auto_shift(&self.engine, &slips, &contacts, dt);
        let e = &self.engine;
        self.rpm = e.rpm();
        self.gear = self.trans.gear.max(0) as usize;
        DriveState {
            rpm: e.rpm(),
            idle_rpm: e.omega_idle * RAD_TO_RPM,
            opt_rpm: e.omega_opt * RAD_TO_RPM,
            max_rpm: e.omega_max * RAD_TO_RPM,
            load: if 0.0 < e.torque_opt { e.torque.abs() / e.torque_opt } else { 0.0 },
            throttle,
            gear: self.trans.gear,
            gear_count: self.trans.count(),
            wheelie: false,
            warble_allowed: true,
            sim_b0: speed.abs(),
            rev_gate: 0.0,
            boost_timer: 0.0,
            boost_duration: 1.0,
            torque_ratio: if 0.0 < e.torque_opt { e.torque / e.torque_opt } else { 0.0 },
            backfire_chance: 0.0,
            shift_request: self.trans.shift_request,
        }
    }
}
pub struct EngineSound {
    model: VehicleEngineSound,
    engine_voices: SetVoices,
    exhaust_voices: SetVoices,
    turbo_voices: Option<SetVoices>,
    drivetrain: InterimDrivetrain,
    previous_distance: Option<f32>,
    /// The mixer group's volume (Player Car or Opponent Car).
    group_volume: f32,
}

impl EngineSound {
    /// Loads `vehicles/<vp>.json` (the car's vehAudio record) and the banks its samples name.
    fn load(banks: &mut Banks, root: &Path, vp: &str, levels: engine_sound::AudioLevels) -> Result<(EngineSound, VehicleAudio)> {
        let path = root.join("vehicles").join(format!("{vp}.json"));
        let json = mc3_assets::overlay::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let audio: VehicleAudio = serde_json::from_str(&json).with_context(|| format!("parsing {}", path.display()))?;
        anyhow::ensure!(!audio.levels.is_empty(), "{vp}: no vehAudio levels");
        let model = VehicleEngineSound::with_turbo(audio.clone(), levels.engine, levels.for_audio(&audio).turbo);
        let engine_voices = SetVoices::new(&model.engine, banks);
        let exhaust_voices = SetVoices::new(&model.exhaust, banks);
        let turbo_voices = model.turbo.as_ref().map(|t| SetVoices::new(t, banks));
        log::info!("engine sound {vp}: engine {} / exhaust {} samples", model.engine.data.samples.len(), model.exhaust.data.samples.len());
        let physics = CarPhysics::load(root.join("vehicles").join(format!("{vp}.physics.json")))?;
        let drivetrain = InterimDrivetrain::new(&physics.stock);
        Ok((EngineSound { model, engine_voices, exhaust_voices, turbo_voices, drivetrain, previous_distance: None, group_volume: player_car_group_volume() }, audio))
    }

    /// `distance`: listener (camera) to car, for attenuation and Doppler.
    fn update(&mut self, audio: &Audio, speed: f32, throttle: f32, distance: f32, dt: f32, sim: Option<DriveState>) {
        // From the ported car simulation when driving it; otherwise the interim coupling.
        let drive = match sim {
            Some(d) => {
                self.drivetrain.rpm = d.rpm;
                self.drivetrain.gear = d.gear.max(0) as usize;
                d
            }
            None => self.drivetrain.update(speed, throttle, dt),
        };
        self.model.update(&drive, dt);
        let doppler = engine_sound::doppler(distance, self.previous_distance.unwrap_or(distance), true);
        self.previous_distance = Some(distance);
        let att = |set: &EngineVoiceSet| engine_sound::attenuation(distance, set.data.near_dist, set.data.far_dist);
        let (ea, xa) = (att(&self.model.engine), att(&self.model.exhaust));
        let g = self.group_volume;
        self.engine_voices.apply(audio, &self.model.engine, ea * g, doppler);
        self.exhaust_voices.apply(audio, &self.model.exhaust, xa * g, doppler);
        if let (Some(v), Some(t)) = (&mut self.turbo_voices, &self.model.turbo) {
            v.apply(audio, t, att(t) * g, doppler);
        }
    }

    /// Moves every voice set to mixer group `mix` with the group's volume.
    fn set_group(&mut self, mix: u8, volume: f32) {
        self.group_volume = volume;
        for v in [&mut self.engine_voices, &mut self.exhaust_voices].into_iter().chain(self.turbo_voices.as_mut()) {
            for t in &mut v.samples {
                t.mix = mix;
            }
        }
    }

    fn stop(&mut self, audio: &Audio) {
        for v in [&mut self.engine_voices, &mut self.exhaust_voices].into_iter().chain(self.turbo_voices.as_mut()) {
            for t in &mut v.samples {
                t.stop(audio);
            }
        }
    }

    /// No turbo (vehAudio +0x58): the setup FUN_002CFB40 builds it only with one local player (session +0x50 = 1).
    fn drop_turbo(&mut self, audio: &Audio) {
        if let Some(v) = &mut self.turbo_voices {
            for t in &mut v.samples {
                t.stop(audio);
            }
        }
        self.turbo_voices = None;
        self.model.turbo = None;
    }
}
/// Tyre voices (audWheel, FUN_0056fe18): skid (+0x80), post-burnout layer (+0x90), chirp (+0x7C) and the
/// soft/hard suspension one-shots (+0x88/+0x8C). They use the default distances (DAT_00619340 = 10 m,
/// DAT_0061933C = 100 m) and Doppler without the doubling flag.
struct TyreSound {
    model: WheelSound,
    skid: HashMap<String, ToneSet>,
    skid_sample: Option<String>,
    /// The post-burnout voice (+0x90) per sample name, and the one in use.
    layers: HashMap<String, ToneSet>,
    layer_sample: String,
    /// The drive-surface loop (+0x84) per sample, the one playing, and the surface entries by sound id.
    drives: HashMap<String, ToneSet>,
    drive_sample: Option<String>,
    entries: Vec<Option<crate::wheel_sound::SurfaceSoundEntry>>,
    chirp: ToneSet,
    soft: ToneSet,
    hard: ToneSet,
    previous_distance: Option<f32>,
    /// The mixer group's volume (Player Car or Opponent Car).
    group_volume: f32,
}

const DEFAULT_NEAR: f32 = 10.0;
const DEFAULT_FAR: f32 = 100.0;

impl TyreSound {
    fn new(data: WheelAudio, banks: &mut Banks, root: &Path) -> TyreSound {
        let mut skid = HashMap::new();
        for name in [&data.skid_sample, &data.burnout_pre_sample] {
            skid.insert(name.clone(), banks.tones(name, ""));
        }
        // The surface table (tune/audio/<name>.sndsurfacesoundlistentry, exported to <audio>/tune/).
        let entries: Vec<Option<crate::wheel_sound::SurfaceSoundEntry>> = crate::wheel_sound::SURFACE_SOUND_FILES
            .iter()
            .map(|n| {
                let t = mc3_assets::tune::Tune::load(root.join("tune").join(format!("{n}.sndsurfacesoundlistentry"))).ok()?;
                let s = |k: &str| t.get(k).and_then(|v| v.first().cloned()).unwrap_or_default();
                Some(crate::wheel_sound::SurfaceSoundEntry {
                    drive_sample: s("DriveSample"),
                    skid_sample: s("SkidSample"),
                    skid_volume: t.f32("SkidVolume", 1.0),
                    pre_burnout: s("PreBurnoutName"),
                    post_burnout: s("PostBurnoutName"),
                })
            })
            .collect();
        let mut drives = HashMap::new();
        let mut layers = HashMap::new();
        layers.insert(data.burnout_post_sample.clone(), banks.tones(&data.burnout_post_sample, ""));
        for e in entries.iter().flatten() {
            for name in [&e.skid_sample, &e.pre_burnout] {
                if !name.is_empty() && !skid.contains_key(name) {
                    skid.insert(name.clone(), banks.tones(name, ""));
                }
            }
            if !e.post_burnout.is_empty() && !layers.contains_key(&e.post_burnout) {
                layers.insert(e.post_burnout.clone(), banks.tones(&e.post_burnout, ""));
            }
            if !e.drive_sample.is_empty() && !drives.contains_key(&e.drive_sample) {
                drives.insert(e.drive_sample.clone(), banks.tones(&e.drive_sample, ""));
            }
        }
        TyreSound {
            layer_sample: data.burnout_post_sample.clone(),
            layers,
            drives,
            drive_sample: None,
            entries,
            chirp: banks.tones(&data.tire_chirp_sample, ""),
            soft: banks.tones(&data.suspension_sound_soft, ""),
            hard: banks.tones(&data.suspension_sound_hard, ""),
            model: WheelSound::new(data),
            skid,
            skid_sample: None,
            previous_distance: None,
            group_volume: player_car_group_volume(),
        }
    }

    /// Moves every tone set to mixer group `mix` with the group's volume.
    fn set_group(&mut self, mix: u8, volume: f32) {
        self.group_volume = volume;
        let sets = self.skid.values_mut().chain(self.layers.values_mut()).chain(self.drives.values_mut());
        for t in sets.chain([&mut self.chirp, &mut self.soft, &mut self.hard]) {
            t.mix = mix;
        }
    }

    fn stop(&mut self, audio: &Audio) {
        let sets = self.skid.values_mut().chain(self.layers.values_mut()).chain(self.drives.values_mut());
        for t in sets.chain([&mut self.chirp, &mut self.soft, &mut self.hard]) {
            t.stop(audio);
        }
    }

    fn update(&mut self, audio: &Audio, wheels: &[WheelInput], speed: f32, x: f32, burnout: f32, in_fluid: bool, distance: f32) {
        let ready = (!self.soft.playing(audio), !self.hard.playing(audio));
        let out = self.model.update(wheels, speed, x, burnout, ready);
        let gain = engine_sound::attenuation(distance, DEFAULT_NEAR, DEFAULT_FAR) * self.group_volume;
        let doppler = engine_sound::doppler(distance, self.previous_distance.unwrap_or(distance), false);
        self.previous_distance = Some(distance);
        if out.chirp {
            self.chirp.stop(audio);
            self.chirp.drive(audio, 1.0, gain, doppler);
        }
        match out.bump.as_deref() {
            Some(n) if n == self.model.data.suspension_sound_soft => self.soft.drive(audio, 1.0, gain, doppler),
            Some(_) => self.hard.drive(audio, 1.0, gain, doppler),
            None => {}
        }
        match out.volume {
            Some(v) => {
                if self.skid_sample.as_deref() != Some(out.sample.as_str()) {
                    if let Some(old) = self.skid_sample.take().and_then(|s| self.skid.get_mut(&s)) {
                        old.stop(audio);
                    }
                    self.skid_sample = Some(out.sample.clone());
                }
                if let Some(set) = self.skid.get_mut(&out.sample) {
                    set.drive(audio, v, gain, out.pitch * doppler);
                }
                if let Some(layer) = self.layers.get_mut(&self.layer_sample) {
                    if out.layer_may_start && !layer.playing(audio) {
                        layer.drive(audio, v, gain, out.pitch * doppler);
                    } else {
                        layer.update(audio, v, gain, out.pitch * doppler);
                    }
                }
            }
            None => {
                self.skid.values_mut().for_each(|s| s.stop(audio));
                self.skid_sample = None;
                self.layers.values_mut().for_each(|s| s.stop(audio));
            }
        }
        // Surface voices (vtable +0x3C, FUN_00570638), after the skid and suspension. The car's fluid state is
        // FUN_00263588.
        let surface = self.model.update_surface(wheels, speed, in_fluid, &self.entries).clone();
        if surface.post_sample != self.layer_sample {
            if let Some(old) = self.layers.get_mut(&self.layer_sample) {
                old.stop(audio);
            }
            self.layer_sample = surface.post_sample.clone();
        }
        let wanted = surface.drive.as_ref().filter(|(_, v)| *v != 0.0).map(|(s, _)| s.clone());
        if self.drive_sample != wanted {
            if let Some(old) = self.drive_sample.take().and_then(|s| self.drives.get_mut(&s)) {
                old.stop(audio);
            }
            self.drive_sample = wanted;
        }
        if let (Some(name), Some((_, v))) = (&self.drive_sample, &surface.drive) {
            if let Some(set) = self.drives.get_mut(name) {
                // Volume +0x74 at pitch +0x78 = 1.0 (FUN_0044A638 / FUN_0044A6A8).
                set.drive(audio, *v, gain, doppler);
            }
        }
    }
}

/// "Player Car Impact" mixer group volume (volumegroup.mix; FUN_00205EE0 slot +0x3C, used by FUN_002CFB40).
fn player_car_impact_group_volume() -> f32 {
    0.84 * option_player_vehicle()
}

/// Collision voices (FUN_0044E1E8): one per tier (tier distances), explosion (15 m / 50 m) and scrape
/// (default 10 m / 100 m). No Doppler on these voices.
struct CollisionSound {
    model: ImpactSound,
    tiers: Vec<ToneSet>,
    explode: ToneSet,
    scrape: ToneSet,
    /// The mixer group's volume (Player Car Impact for the player, the car's group otherwise).
    group_volume: f32,
}

impl CollisionSound {
    fn new(data: ImpactAudio, banks: &mut Banks) -> CollisionSound {
        // Names without a bank use "Impacts_1" (the Impacts group name + "_1").
        // The player's impacts play in mix group 11 `Player Car Impact` (the vehAudio setup FUN_002CFB40 passes manager
        // +0x3C to its impact object).
        let mixed = |mut t: ToneSet| {
            t.mix = 11;
            t
        };
        let tiers = data.tiers.iter().map(|t| mixed(banks.tones(&t.sound_name, "Impacts_1"))).collect();
        CollisionSound { tiers, explode: mixed(banks.tones(&data.explode_sound, "Impacts_1")), scrape: mixed(banks.tones(&data.scrape_sound, "Impacts_1")), model: ImpactSound::new(data), group_volume: player_car_impact_group_volume() }
    }

    /// FUN_002CFB40: with the audio object's +0x10 set (the AI's FUN_002CF530(obj, 1, 1, 0)) the impact object takes the
    /// car's own group instead of manager +0x3C.
    fn set_group(&mut self, mix: u8, volume: f32) {
        self.group_volume = volume;
        for t in self.tiers.iter_mut().chain([&mut self.explode, &mut self.scrape]) {
            t.mix = mix;
        }
    }

    fn stop(&mut self, audio: &Audio) {
        for t in self.tiers.iter_mut().chain([&mut self.explode, &mut self.scrape]) {
            t.stop(audio);
        }
    }

    fn update(&mut self, audio: &Audio, velocity: f32, distance: f32) {
        let out = self.model.update(velocity);
        let g = self.group_volume;
        if let Some((i, vol)) = out.impact {
            let t = &self.model.data.tiers[i];
            let gain = engine_sound::attenuation(distance, t.near_distance, t.far_distance) * g;
            self.tiers[i].stop(audio);
            self.tiers[i].drive(audio, vol, gain, 1.0);
        }
        if out.explode {
            self.explode.stop(audio);
            self.explode.drive(audio, 1.0, engine_sound::attenuation(distance, 15.0, 50.0) * g, 1.0);
        }
        let gain = engine_sound::attenuation(distance, 10.0, 100.0) * g;
        match out.scrape {
            // While scraping the loop (re)starts and takes the speed pitch; while fading only its volume changes.
            Some((vol, Some(pitch))) => self.scrape.drive(audio, vol, gain, pitch),
            Some((vol, None)) => self.scrape.update(audio, vol, gain, 1.0),
            None => self.scrape.stop(audio),
        }
    }
}

/// A playlist's song picker (the game's playlist object, vtable 0x6247B0; pick FUN_00209270 via FUN_00209430).
#[derive(Clone, Debug)]
pub struct Playlist {
    pub songs: Vec<String>,
    /// +0x08: the last picked index.
    current: usize,
    /// +0x0C: unplayed-song bitmask for playlists under 32 songs.
    unplayed: u32,
    /// +0x10: the picks left (FUN_002088C0 sets 100000; FUN_00209430 takes one per try and returns −1 at 0).
    budget: u32,
}

impl Playlist {
    /// `num_songs: n` then one path per line; text from `#` and leading/trailing blanks are dropped
    /// (FUN_00208AB0).
    pub fn parse(text: &str) -> Playlist {
        let mut lines = text.lines();
        let n: usize = lines
            .by_ref()
            .find_map(|l| l.trim().strip_prefix("num_songs:").map(|v| v.trim().parse().unwrap_or(0)))
            .unwrap_or(0);
        let songs = lines
            .filter_map(|l| {
                let t = l.trim_start();
                let end = t.find(|c: char| c <= ' ' || c == '#').unwrap_or(t.len());
                (end > 0).then(|| t[..end].to_owned())
            })
            .take(n)
            .collect();
        Playlist { songs, current: 0, unplayed: 0, budget: 100_000 }
    }

    /// FUN_00209270: 0 or 1 songs → 0; 2 → alternate; under 32 → random unplayed song (refilled when all have
    /// played); otherwise random, never the current one. Random numbers are the game's `rand()`.
    pub fn pick(&mut self, rand: &mut GameRand) -> Option<usize> {
        let n = self.songs.len();
        if self.budget == 0 {
            return None;
        }
        self.budget -= 1;
        if n == 0 {
            return None;
        }
        let i = match n {
            1 => 0,
            2 => self.current ^ 1,
            n if n >= 32 => loop {
                let i = rand.next() as usize % n;
                if i != self.current {
                    break i;
                }
            },
            n => {
                if self.unplayed == 0 {
                    self.unplayed = (1u32 << n) - 1;
                }
                let i = loop {
                    let i = rand.next() as usize % n;
                    if self.unplayed >> i & 1 != 0 {
                        break i;
                    }
                };
                // FUN_00209430 clears the picked song's bit.
                self.unplayed ^= 1 << i;
                i
            }
        };
        self.current = i;
        Some(i)
    }
}

/// FUN_001AD438 / FUN_001AD520 with their third argument 1: +0x14 one song on or back; past either end −1 (silence),
/// and from −1 forward to the first song or back to the last.
fn step_index(index: i32, n: i32, forward: bool) -> i32 {
    if forward {
        if index + 1 >= n { -1 } else { index + 1 }
    } else if index == -1 {
        n - 1
    } else if index - 1 < 0 {
        -1
    } else {
        index - 1
    }
}

/// The music channels (DAT_006144D8 table; `CM_Music_Channel_<name>`) and their list file prefixes under
/// `tune/audio/playlist/city/sd/music/` (FUN_001AC848; channel 5 uses the city name, `sd`).
pub const MUSIC_CHANNELS: [(&str, &str); 6] = [("Rap", "rap"), ("Pop", "pop"), ("Techno", "techno"), ("Drum", "drums_bass"), ("Dance", "dance_hall"), ("All_Cities", "sd")];

/// FUN_001AC848's three lists of channel `ch`: race (+0x20), race over (+0x28), race over lost (+0x30).
pub fn channel_lists(ch: usize) -> [String; 3] {
    let p = MUSIC_CHANNELS[ch.min(5)].1;
    if ch >= 5 {
        [p.to_string(), format!("{p}_raceover_music"), format!("{p}_raceover_lose_music")]
    } else {
        [format!("{p}_race_music"), format!("{p}_raceover_music"), format!("{p}_raceover_lose_music")]
    }
}

/// Background-loaded music: the race list of the selected music channel (DAT_006144D0, 5 "All_Cities" by default),
/// `tune/audio/playlist/city/<city 0>/music/<list>.play` with city 0 = sd (FUN_001AC848); every city's folder
/// holds the same lists. Songs are `music\<genre>\<name>` → `streams/music/<genre>/<name>.rstm`.
struct Music {
    root: PathBuf,
    /// The current list (+0x18).
    playlist: Playlist,
    /// The channel's race list (+0x20[ch]), kept for the session reset FUN_001AD2A0.
    race: Playlist,
    /// The channel's race-over lists (+0x28[ch] won, +0x30[ch] lost) and `transitions` (+0x38).
    over: [Playlist; 2],
    transitions: Playlist,
    /// +7: set by the race-over handler; song starts then show no title.
    quiet: bool,
    rand: GameRand,
    /// The manager's stream slot +8, which the city walla shares, and its voice.
    slot: StreamSlot,
    voice: StreamVoice,
    /// +0x0C: 10 s after a song was stepped to (FUN_001AD7B8), in which no other is picked.
    hold: f32,
    /// The sound manager's +0x70: the front end's sounds are up (FUN_002078D8).
    menus: bool,
    enabled: bool,
    pub title: String,
    /// Music manager +0x14: the playing song's index in the list, −1 when MUSIC_UP / MUSIC_DOWN stepped past an end
    /// (silence until the next step).
    index: i32,
    /// DAT_006144C8: the 0.33 s guard between steps, counted down by dt in the manager update FUN_001ADEC8.
    guard: f32,
    /// +8: seconds of the leaving fade left.
    fade: f32,
    /// The song-title string ids FUN_001ADA78 queued (as HUD splash 24) since the game last took them.
    titles: Vec<String>,
    /// The city folder of the front-end / garage / race-editor lists (FUN_004B7168, the current city's name).
    city: String,
    /// Sound manager +0x71: set when a song is picked (FUN_001AD628 / FUN_001AD728 / FUN_001AD7B8), cleared when
    /// the songs are stepped off (FUN_001AD7B8 at −1); the constructor FUN_00205EE0 sets it. The city walla plays only
    /// while it is clear or the Music option is at most 0.005 (FUN_00208090).
    on: bool,
}

/// FUN_001AD9A0 + FUN_001ADA78: the string id of a song's title. The playlist path (`music\<genre>\<name>`, the list's
/// name for the index, vt+0x18) gets its first `\` (or, with none, its first `/`) made `_`; then the next `\` too, or,
/// with none, the text is cut at the next `/`. Index −1 (stepped past an end) is `music_Off`. E.g.
/// `music\Techno\AztecMystic_Aguila` → `music_Techno_AztecMystic_Aguila` (every song of the list has its id in
/// `mcstrings01`, two-line titles such as `"Dude"` / `by Beenie Man feat. Ms. Thing`).
pub fn title_id(song: Option<&str>) -> String {
    let Some(song) = song else { return "music_Off".into() };
    let mut b: Vec<char> = song.chars().collect();
    if let Some(i) = b.iter().position(|&c| c == '\\').or_else(|| b.iter().position(|&c| c == '/')) {
        b[i] = '_';
    }
    if let Some(i) = b.iter().position(|&c| c == '\\') {
        b[i] = '_';
    } else if let Some(i) = b.iter().position(|&c| c == '/') {
        b.truncate(i);
    }
    b.into_iter().collect()
}

impl Music {
    fn new(root: &Path, channel: usize, walla_level: f32) -> Music {
        let dir = root.join("tune").join("playlist").join("city").join("sd").join("music");
        let read = |path: PathBuf| {
            let l = mc3_assets::overlay::read_to_string(&path).map(|t| Playlist::parse(&t)).unwrap_or_else(|_| Playlist::parse(""));
            log::info!("music: {} songs in {}", l.songs.len(), path.display());
            l
        };
        let [race, won, lost] = channel_lists(channel).map(|n| read(dir.join(format!("{n}.play"))));
        let playlist = race.clone();
        let over = [won, lost];
        let transitions = read(root.join("tune").join("playlist").join("transitions.play"));
        // The song pick draws from the game's one rand() seed DAT_006D5558 (GU-35).
        Music { root: root.to_path_buf(), playlist, race, over, transitions, quiet: false, rand: GameRand::shared(), slot: StreamSlot::default(), voice: StreamVoice::new(root, walla_level), hold: 0.0, menus: false, enabled: true, title: String::new(), index: 0, guard: 0.0, fade: 0.0, titles: Vec::new(), city: "sd".into(), on: true }
    }

    /// Music events 2 / 6 (FUN_001ADD88 with 0 `frontend` / 1 `raceeditor`) and 0 (FUN_001ADC58, `garage`): +7 = 0,
    /// the list `city/<city>/music/<name>.play` (format 0x63975E) is loaded into +0x1C (none when it fails to load),
    /// then FUN_001AD2A0 stops channel 0, makes +0x1C the current list (+4 or +5 set) and clears +0xC / +8 / +0x10,
    /// and FUN_001AD728 queues a random pick (FUN_00209430 → +0x14, no title) that the update FUN_001ADEC8 starts
    /// (FUN_00205848) once the channel is idle. Later songs come from the update's FUN_001AD628, as in a race.
    fn enter_list(&mut self, audio: &Audio, name: &str) {
        let path = self.root.join("tune").join("playlist").join("city").join(&self.city).join("music").join(format!("{name}.play"));
        let list = mc3_assets::overlay::read_to_string(&path).map(|t| Playlist::parse(&t)).unwrap_or_else(|_| Playlist::parse(""));
        log::info!("music: {} songs in {}", list.songs.len(), path.display());
        self.stop(audio, false);
        self.menus = name == "frontend";
        self.hold = 0.0;
        self.quiet = false;
        self.guard = 0.0;
        self.playlist = list;
        self.index = 0;
        if !self.enabled {
            return;
        }
        // FUN_001AD728 sets +0x71 before its pick.
        self.on = true;
        let Some(i) = self.playlist.pick(&mut self.rand) else { return };
        self.index = i as i32;
        self.start(audio);
    }

    /// Music events 1 (FUN_001ADD38, garage leave) and 3 (FUN_001ADE80, front-end leave): +7 = 0, the current list
    /// +0x18 = 0 and +0x1C is released, so the update picks no further song; the leaving state's sound calls
    /// (FUN_00207980 / FUN_00207838, FUN_002071B0) end the front end's sounds, here the playing song stops. The next
    /// race's FUN_001AD2A0 brings the race list back.
    fn leave_list(&mut self, audio: &Audio) {
        self.stop(audio, true);
        self.fade = 0.0;
        self.menus = false;
        self.quiet = false;
        self.playlist = Playlist::parse("");
        self.titles.clear();
    }

    /// FUN_001AD3F8: no further song, and the playing one fades out over +8 = 0.5 s.
    fn fade_out(&mut self) {
        self.quiet = false;
        self.playlist = Playlist::parse("");
        self.titles.clear();
        self.fade = 0.5;
    }

    /// The fade in FUN_001ADEC8: the volume 2 · +8, then the stop.
    fn fade_step(&mut self, audio: &Audio, dt: f32) {
        if self.fade <= 0.0 {
            return;
        }
        let gate = self.gate();
        self.slot.set_volume(2.0 * self.fade, MUSIC, gate, &mut self.voice.with(audio));
        self.fade -= dt;
        if self.fade <= 0.0 {
            self.stop(audio, true);
        }
    }

    /// The options' tests on the slot (`Gate`).
    fn gate(&self) -> Gate {
        let music = 0.005 < option_music();
        Gate { music, walla: !(self.on && music) && 0.005 <= option_sfx() }
    }

    /// FUN_00205A78(mgr, 0, force).
    fn stop(&mut self, audio: &Audio, force: bool) {
        let gate = self.gate();
        self.slot.stop(MUSIC, force, gate, &mut self.voice.with(audio));
    }

    /// FUN_00205D50(1.0, mgr, 0) and FUN_002058B0(0, mgr, 0, song) for song +0x14.
    fn start(&mut self, audio: &Audio) {
        let Some(song) = usize::try_from(self.index).ok().and_then(|i| self.playlist.songs.get(i)) else { return };
        let gate = self.gate();
        self.title = song.rsplit(['\\', '/']).next().unwrap_or(song).replace('_', " - ");
        self.fade = 0.0;
        self.slot.set_volume(1.0, MUSIC, gate, &mut self.voice.with(audio));
        self.slot.start(MUSIC, song, gate);
    }

    /// FUN_001ADA78: the title splash, whose channel is emptied first, so only the last one counts.
    fn show_title(&mut self) {
        let song = usize::try_from(self.index).ok().and_then(|i| self.playlist.songs.get(i)).map(String::as_str);
        self.titles = vec![title_id(song)];
    }

    /// FUN_001AD628: the next song when one ends (or at the start), a random pick (FUN_00209430) that becomes +0x14;
    /// nothing while +0x14 is −1.
    /// With the Music option at 0 the slot refuses the song, but the pick, +0x71 and the title are still made.
    fn next(&mut self, audio: &Audio) {
        if !self.enabled || self.index < 0 || 0.0 < self.guard {
            return;
        }
        // FUN_00209430 tries twice when a picked stream is missing.
        let mut found = false;
        for _ in 0..2 {
            let Some(i) = self.playlist.pick(&mut self.rand) else { return };
            self.index = i as i32;
            found = StreamVoice::path(&self.root, &self.playlist.songs[i]).on_disk();
            if found {
                break;
            }
        }
        // FUN_001AD628 sets +0x71 after its pick (0x1AD6C0).
        self.on = true;
        if found {
            self.start(audio);
        }
        // FUN_001AD628 then FUN_001ADA78, unless +7 (set by the race-over handler FUN_001AD350).
        if !self.quiet {
            self.show_title();
        }
    }

    /// FUN_001AD350 (audio event 10): unless +0x14 is −1, +0x10 = 1, +0xC = 0, +7 = 1 (no more titles), the list
    /// becomes `transitions` (+0x38) and FUN_001AD628 plays a stinger from it at once; then the list becomes the
    /// channel's race-over list, won (+0x28) when the local player's place (FUN_001A4DC8) is 1, else lost (+0x30),
    /// which FUN_001AD628 picks from when the stinger ends.
    fn race_over(&mut self, audio: &Audio, won: bool) {
        if self.index == -1 {
            return;
        }
        self.quiet = true;
        let [w, l] = &self.over;
        let next = if won { w.clone() } else { l.clone() };
        self.playlist = self.transitions.clone();
        // FUN_001AD628 plays only once the 0.33 s step guard has run out.
        self.next(audio);
        self.playlist = next;
    }

    /// MUSIC_UP (event 35, FUN_001AD438) / MUSIC_DOWN (event 34, FUN_001AD520), both with their third argument 1: unless
    /// the 0.33 s guard runs, +0x14 steps by one; past the last song (or before the first) it becomes −1, and from −1
    /// a step back goes to the last song (a step forward to the first). Then FUN_001AD7B8 plays song +0x14 by index
    /// (FUN_00209510), or stops the music at −1; the guard restarts at 0.33 s.
    fn step(&mut self, audio: &Audio, forward: bool) {
        if !self.enabled || 0.0 < self.guard {
            return;
        }
        self.index = step_index(self.index, self.playlist.songs.len() as i32, forward);
        self.guard = 0.33;
        // FUN_001AD7B8: +0x71 = 0 at −1 (0x1AD83C), else 1 (0x1AD870).
        self.on = self.index >= 0;
        if self.on {
            self.start(audio);
            self.hold = 10.0;
        } else {
            self.stop(audio, false);
            self.title = "off".into();
        }
        // FUN_001AD7B8 → FUN_001ADA78: the song's title, or `music_Off` at −1.
        self.show_title();
    }

    /// The manager update FUN_001ADEC8: a song is picked while channel 0 has neither one playing nor one to come. With
    /// the Music option at 0 that is every frame.
    fn update(&mut self, audio: &Audio, dt: f32) {
        self.fade_step(audio, dt);
        self.guard = (self.guard - dt).max(0.0);
        self.hold = (self.hold - dt).max(0.0);
        if self.enabled && !self.playlist.songs.is_empty() && !self.slot.busy(MUSIC) && !self.slot.waiting(MUSIC, &self.voice.with(audio)) && self.hold <= 0.0 {
            self.next(audio);
        }
    }

    /// The sound manager's slot update FUN_00206B00, after the music's and the walla's.
    fn update_slot(&mut self, audio: &Audio) {
        let mut voice = self.voice.with(audio);
        voice.poll();
        self.slot.update(self.menus, &mut voice);
    }
}

/// The cop radio speech pools (FUN_001B9468, table 0x63B1F0: `city/<c>/cop/cop_…` at speech manager +0x98 + 4k,
/// the `heli_…` versions 0x24 later; the helicopter has no `whacky`, `barricade`, `damage_out` or `detain`).
pub const COP_SPEECH: [&str; 9] = ["entering_pursuit", "request_backup", "responding_to_call", "whacky", "warning", "loses_player", "barricade", "damage_out", "detain"];

/// Speech events (FUN_001A4660 → FUN_001A4C18) the cops raise (audio.md "Speech triggers").
pub mod speech_event {
    pub const DETAIN: u8 = 0x25;
    pub const WARNING: u8 = 0x26;
    pub const REQUEST_BACKUP: u8 = 0x27;
    pub const RESPONDING: u8 = 0x28;
    pub const ENTERING_PURSUIT: u8 = 0x29;
    pub const LOSES_PLAYER: u8 = 0x2A;
    pub const BARRICADE: u8 = 0x2B;
    /// FUN_001BA000: the pre-race chatter (argument bit 0: a chopper among the cars, bit 1: a muscle car).
    pub const PRERACE: u8 = 0x07;
    /// FUN_001BA4D0: a hookman's pre-race line, the argument city | hookman << 8 (`GameAudio::hookman_speech`).
    pub const HOOKMAN: u8 = 0x34;
    /// FUN_001B8938: the narrator pool +0xE0 (`GameAudio::narrator_speech`), raised by a tournament's announcement.
    pub const NARRATOR: u8 = 0x35;
    /// FUN_001BABE0: the speech manager's pause flag +0x08 (FUN_001A4660 case 9, from the Race Over pause list).
    pub const RACE_OVER_PAUSE: u8 = 0x09;
    /// The career's post-race reward speech (FUN_003DD9B8): 0x2F / 0x30 `unlock_parts` (FUN_001BA690), 0x31
    /// `unlock_paint` (FUN_001BA618), 0x32 the race result (FUN_001BA780, `GameAudio::race_result_speech`).
    pub const UNLOCK_PERFORMANCE: u8 = 0x2F;
    pub const UNLOCK_PARTS: u8 = 0x30;
    pub const UNLOCK_PAINT: u8 = 0x31;
    /// FUN_001BA708: the `upgrade` pool (also called by the speech update's garage lines).
    pub const UPGRADE: u8 = 0x33;
}

/// `Speech::play`'s id of the narrator pool +0xE0 (outside the other pools' ranges).
const NARRATOR_POOL: usize = 500;

/// FUN_001B89B0's nine garage / result pools (+0x14 + 4 · i), by situation.
pub mod garage_pool {
    pub const UPGRADE: usize = 0;
    pub const CRUISE_CAN_UPGRADE: usize = 1;
    pub const LOST_POSITIVE: usize = 2;
    pub const LOST_NEGATIVE: usize = 3;
    pub const LOST_CAN_UPGRADE: usize = 4;
    pub const WON: usize = 5;
    // 6 `unlock_performance_parts` is built, but no handler plays +0x2C (0x2F plays +0x34).
    pub const UNLOCK_PAINT: usize = 7;
    pub const UNLOCK_PARTS: usize = 8;
}

/// FUN_001B89B0: the `.play` lists (under `tune/playlist`) appended into each garage pool for the city (`city/<c>/…`,
/// the city record's name), the player car's class (vehicle record +8: 0 culture .. 6 sportbike) and whether that
/// class is a two-wheeler (FUN_004B2188: 5, 6, 7, 10). City index 3 (Tokyo) adds no `narrator/` lists.
pub fn garage_lists(city: &str, tokyo: bool, class: i32) -> [Vec<String>; 9] {
    let bike = matches!(class, 5 | 6 | 7 | 10);
    let m = |n: &str| format!("city/{city}/mechanic/{n}");
    let n = |n: &str| format!("narrator/{n}");
    let mut out: [Vec<String>; 9] = Default::default();
    // 0: upgrade.
    let o = &mut out[0];
    o.push(m("upgrade_gen"));
    if !tokyo {
        o.push(n("upgrade_gen"));
    }
    let per_class = match class {
        1 => Some("suv"),
        2 => Some("super"),
        3 => Some("luxury"),
        4 => Some("muscle"),
        5 => Some("chopper"),
        6 => Some("sportbike"),
        _ => None,
    };
    if let Some(c) = per_class {
        if !tokyo {
            o.push(n(&format!("upgrade_{c}")));
        }
        o.push(m(&format!("upgrade_{c}")));
    }
    if bike {
        o.push(m("upgrade_bike"));
    } else {
        if !tokyo {
            o.push(n("upgrade_car"));
        }
        o.push(m("upgrade_car"));
    }
    // 1: cruise, can upgrade.
    out[1].push(m("cruise_gen_canupgrade"));
    if !tokyo {
        out[1].push(n("cruise_gen_canupgrade"));
    }
    if !bike {
        out[1].push(m("cruise_car_canupgrade"));
    }
    // 2 / 3: lost, positive / negative.
    for (i, general) in [(2, "lose_gen_positive"), (3, "lose_gen_negative")] {
        out[i].push(m(general));
        if !bike {
            out[i].push(m("lose_car"));
        }
    }
    // 4: lost, can upgrade.
    out[4].push(m("lose_gen_canupgrade"));
    out[4].push(m("lose_gen_stock"));
    if !bike {
        out[4].push(m("lose_car"));
        out[4].push(m("lose_car_canupgrade"));
    }
    // 5: won.
    out[5].push(m("win_gen"));
    if !tokyo {
        out[5].push(n("win_gen"));
        let c = match class {
            0 => Some("tuner"),
            1 => Some("suv"),
            2 => Some("super"),
            3 => Some("luxury"),
            4 => Some("muscle"),
            5 => Some("chopper"),
            6 => Some("bikes"),
            _ => None,
        };
        if let Some(c) = c {
            out[5].push(n(&format!("win_{c}")));
        }
    }
    if !bike {
        out[5].push(m("win_car"));
    }
    out[6].push(m("unlock_performance_parts"));
    out[7].push(m("unlock_paint"));
    out[8].push(m("unlock_parts"));
    out
}

/// FUN_001BA780's choice for a race that was not won (event 0x32; `place` FUN_001A4DC8's best local place, `racers`
/// the vehicle list's count DAT_0070E584 +0x28, `record` the current race's (retry score +0x0C, target +0x08) from
/// FUN_004C7D28, `can_upgrade` FUN_001B9AA0's cap above the car's rating +0xDC). The draws are the shared `rand()`
/// / 32768: with retries above the target, f = 1 / (retries − target) scales them: a car that can upgrade and a
/// draw · f above 0.5 picks `lost, can upgrade`; else a draw · f above 0.5 `lost, negative`, else one above 0.75
/// `lost, positive`, else one not above 0.5 nothing, else `lost, negative`. Otherwise a draw above 0.75 picks
/// `lost, positive`, else one not above 0.25 nothing, else `lost, negative` only in last place. No record:
/// `lost, positive`.
pub fn lost_pool(place: i32, racers: i32, record: Option<(f32, f32)>, can_upgrade: bool, rand: &mut GameRand) -> Option<usize> {
    use garage_pool::*;
    let mut r = || rand.next() as f32 * 3.051_757_8e-5;
    let Some((retries, target)) = record else { return Some(LOST_POSITIVE) };
    if target < retries {
        let f = 1.0 / (retries - target);
        if can_upgrade && 0.5 < r() * f {
            return Some(LOST_CAN_UPGRADE);
        }
        if 0.5 < r() * f {
            return Some(LOST_NEGATIVE);
        }
        if 0.75 < r() * f {
            return Some(LOST_POSITIVE);
        }
        return (0.5 < r() * f).then_some(LOST_NEGATIVE);
    }
    if 0.75 < r() {
        return Some(LOST_POSITIVE);
    }
    if r() <= 0.25 || place != racers {
        return None;
    }
    Some(LOST_NEGATIVE)
}

/// FUN_001B9AA0: the rating an upgrade could reach, from the career unlocker's `PERF` rules for the car's group
/// (vehicle record +4; FUN_004D46D0(unlocker, group, level) = `IsUnlocked(9, group << 16 | level, 1)`): level 2 → 94,
/// else level 1 → 45, else 0.
pub fn upgrade_cap(level1: bool, level2: bool) -> i8 {
    if level2 {
        0x5E
    } else if level1 {
        0x2D
    } else {
        0
    }
}

/// What the speech update's career lines read (FUN_001B9B34, career and offline): the career root's left state
/// (FUN_004C0928, +0x24), the player car config's part-change bits +0xD8 (counted by FUN_004AE318) and rating +0xDC,
/// the upgrade cap (`upgrade_cap`) and the profile's money (+0xAC0).
#[derive(Clone, Copy, Debug, Default)]
pub struct CareerSpeech {
    pub left_state: i32,
    pub changed_bits: u32,
    pub rating: i8,
    pub cap: i8,
    pub money: i32,
}

/// The speech manager's cop part (FUN_001B89B0 object): the cop pools, the silence timers +0xF8 / +0xFC (0 at the
/// reset FUN_001B9E0C), the busy flag +0x100 and the pending responding (+0x101) and backup (+0x102, its heli flag
/// +0x104) lines. Lines are `speech\<…>` → `streams/speech/<…>.rstm`, played in mix group 1 (Speech).
struct Speech {
    root: PathBuf,
    pools: Vec<Playlist>,
    /// FUN_001B8790: `prerace/chopper`, `prerace/muscle`, `prerace/generic` at +0xE8 / +0xEC / +0xF0.
    prerace: [Playlist; 3],
    /// FUN_001B91F8: the hookmen's pre-race pools (+0x10, count +0x0C, 12-byte {city, hookman, pool}).
    hookmen: Vec<(i32, i32, Playlist)>,
    /// +0xE0: the narrator pool (FUN_001B88B8), `NARRATOR_POOL` in `play`.
    narrator: Option<Playlist>,
    /// FUN_001B95B8's `city/<city>/ped/ped_{male,female}_drastic{,_quick}` (+0x38 / +0x3C / +0x58 / +0x5C), the
    /// pools event 0x24 reads; no `_quick` playlist ships, so those stay empty (a failed load leaves the slot 0).
    peds: [Playlist; 4],
    /// FUN_001B89B0's garage pools (+0x14 + 4 · i, `garage_pool`), built in career offline (`load_garage_speech`).
    garage: Vec<Playlist>,
    rand: GameRand,
    timers: [f32; 2],
    busy: bool,
    responding: bool,
    backup: Option<bool>,
    /// +0x08: paused by event 9 until the next set-up.
    paused: bool,
    /// DAT_00614510 / DAT_00614511 (cleared by the set-up FUN_001B9778): the update's upgrade line and its
    /// can-upgrade line were said.
    upgrade_said: bool,
    can_upgrade_said: bool,
    /// The career's inputs for the update's lines (None outside a career session).
    career: Option<CareerSpeech>,
    current: Option<VoiceId>,
    loading: Option<Receiver<Result<Sound>>>,
    /// The sound manager's speech slot (FUN_002058B0 with type 1): the loaded line waiting for its start, the delay
    /// +4 still to run, the beep byte +0 and the slot's mix group (1, or 13 / 2 after FUN_00205A20).
    ready: Option<Sound>,
    wait: f32,
    beep: bool,
    mix: u8,
}

/// The city's playlist folder name, when it has one.
fn music_city(root: &Path, city: Option<&str>) -> Option<String> {
    city.filter(|c| root.join("tune").join("playlist").join("city").join(c).dir_on_disk()).map(str::to_ascii_lowercase)
}

impl Speech {
    /// The city's cop lines (18 pools) and pedestrian lines.
    fn city_lines(root: &Path, city: Option<&str>) -> (Vec<Playlist>, [Playlist; 4]) {
        let city = city.unwrap_or("sd");
        let dir = root.join("tune").join("playlist").join("city").join(city).join("cop");
        let pools: Vec<Playlist> = ["cop", "heli"]
            .iter()
            .flat_map(|who| COP_SPEECH.iter().map(move |line| (who, line)))
            .map(|(who, line)| {
                let none = *who == "heli" && matches!(*line, "whacky" | "barricade" | "damage_out" | "detain");
                let text = if none { String::new() } else { mc3_assets::overlay::read_to_string(dir.join(format!("{who}_{line}.play"))).unwrap_or_default() };
                Playlist::parse(&text)
            })
            .collect();
        log::info!("speech: {} cop lines ({})", pools.iter().take(9).map(|p| p.songs.len()).sum::<usize>(), dir.display());
        let ped_dir = root.join("tune").join("playlist").join("city").join(city).join("ped");
        let ped = |n: &str| Playlist::parse(&mc3_assets::overlay::read_to_string(ped_dir.join(format!("ped_{n}.play"))).unwrap_or_default());
        (pools, [ped("male_drastic"), ped("male_drastic_quick"), ped("female_drastic"), ped("female_drastic_quick")])
    }

    fn new(root: &Path, city: Option<&str>) -> Speech {
        let (pools, peds) = Self::city_lines(root, city);
        let pre = |n: &str| Playlist::parse(&mc3_assets::overlay::read_to_string(root.join("tune").join("playlist").join("prerace").join(format!("{n}.play"))).unwrap_or_default());
        let prerace = [pre("chopper"), pre("muscle"), pre("generic")];
        Speech {
            root: root.to_path_buf(),
            pools,
            prerace,
            hookmen: Vec::new(),
            narrator: None,
            peds,
            garage: Vec::new(),
            rand: GameRand::shared(),
            timers: [0.0; 2],
            busy: false,
            responding: false,
            backup: None,
            paused: false,
            upgrade_said: false,
            can_upgrade_said: false,
            career: None,
            current: None,
            loading: None,
            ready: None,
            wait: 0.0,
            beep: false,
            mix: 1,
        }
    }

    /// FUN_001BABF8(gap, delay, manager, pool, channel, index −1): nothing while paused (+8) or busy (+0x100) or
    /// before the channel's silence timer passes `gap`; else a line picked by the playlist rule (FUN_00209430) goes to
    /// the sound manager's speech slot (FUN_002058B0(delay, manager, 1, line): group 1, the beep byte set, the start
    /// `delay` seconds away), the manager turns busy and the timer restarts. Returns whether a line started.
    fn play(&mut self, gap: f32, delay: f32, pool: usize, slot: usize) -> bool {
        if self.paused || self.busy || self.timers[slot] <= gap {
            return false;
        }
        let list = match pool {
            400..=408 => match self.garage.get_mut(pool - 400) {
                Some(l) => l,
                None => return false,
            },
            100..=102 => &mut self.prerace[pool - 100],
            NARRATOR_POOL => match self.narrator.as_mut() {
                Some(l) => l,
                None => return false,
            },
            300..=303 => &mut self.peds[pool - 300],
            200.. => match self.hookmen.get_mut(pool - 200) {
                Some(h) => &mut h.2,
                None => return false,
            },
            _ => match self.pools.get_mut(pool) {
                Some(l) => l,
                None => return false,
            },
        };
        let Some(i) = list.pick(&mut self.rand) else { return false };
        let mut path = self.root.join("streams");
        for part in list.songs[i].split(['\\', '/']) {
            path.push(part);
        }
        path.set_extension("rstm");
        log::info!("speech: {}", list.songs[i]);
        let (tx, rx) = channel();
        mc3_assets::jobs::spawn("speech load", None, move || {
            let _ = tx.send(mc3_audio::load_rstm(&path));
        });
        self.loading = Some(rx);
        self.ready = None;
        self.wait = delay;
        self.beep = true;
        self.mix = 1;
        self.busy = true;
        self.timers[slot] = 0.0;
        true
    }

    /// The garage's drive-out (FUN_00332090): the slot's voice stopped (FUN_00205A78(mgr, 1, 1)), then
    /// `Stream:garage/<class>` without delay (FUN_002058B0(0, mgr, 1, …)) in group 2 (`Player Car`) without the beep
    /// (FUN_00205A20(mgr, 1, 2)). The dirt bike and ATV classes have no stream.
    fn garage_drive_out(&mut self, audio: &Audio, class: &str) {
        if let Some(v) = self.current.take() {
            audio.stop(v);
        }
        (self.loading, self.ready) = (None, None);
        let path = self.root.join("streams/garage").join(format!("{class}.rstm"));
        if !path.file_on_disk() {
            log::warn!("garage drive-out: no {}", path.display());
            return;
        }
        log::info!("speech: garage/{class}");
        let (tx, rx) = channel();
        mc3_assets::jobs::spawn("speech load", None, move || {
            let _ = tx.send(mc3_audio::load_rstm(&path));
        });
        self.loading = Some(rx);
        (self.wait, self.beep, self.mix, self.busy) = (0.0, false, 2, true);
    }

    /// FUN_001BA158 (`GameAudio::ped_speech`): returns whether a line started.
    fn ped(&mut self, female: bool, speed: f32) -> bool {
        const MPH: f32 = 0.44704;
        if !(10.0 * MPH <= speed && speed <= 125.0 * MPH) {
            return false;
        }
        self.play(2.0, 0.0, 300 + usize::from(85.0 * MPH < speed) + 2 * usize::from(female), 1)
    }

    /// FUN_001A4C18's cop cases (`heli` the event's last argument): 0x25 `detain` (gap 5 s), 0x26 `warning` (4 s),
    /// 0x27 `request_backup` (8 s; refused, it is kept for the update), 0x28 the responding flag, 0x29
    /// `entering_pursuit` (8 s), 0x2A `loses_player` (2 s), 0x2B `barricade` (4 s); channel 0.
    fn event(&mut self, id: u8, arg: u32) {
        let heli = arg != 0;
        let h = if heli { 9 } else { 0 };
        match id {
            // FUN_001BA000 (outside network play, with the career root's left state FUN_004C0928 ≠ 3 and AI cars;
            // the caller tests those): chopper, else muscle, else the generic chatter, gap −1, no delay (only busy
            // stops it); then FUN_00205A20(manager, 1, 13) moves the speech slot's voice to mix group 13 (`Prop
            // Whoosh Bys`, option category 0: the SFX volume) and clears its beep byte, until the next line's
            // FUN_002058B0 puts it back in group 1.
            speech_event::PRERACE => {
                self.play(-1.0, 0.0, if arg & 1 != 0 { 100 } else if arg & 2 != 0 { 101 } else { 102 }, 0);
                self.mix = 13;
                self.beep = false;
            }
            // FUN_001BABE0: +0x08 set (from the Race Over pause list FUN_00358BF0); FUN_001BABF8 and the update's
            // lines stop until the next set-up (FUN_001A43E8 → FUN_001B9E08 at a game-state load).
            speech_event::RACE_OVER_PAUSE => self.paused = true,
            speech_event::DETAIN => {
                self.play(5.0, 0.0, 8, 0);
            }
            speech_event::WARNING => {
                self.play(4.0, 0.0, 4 + h, 0);
            }
            speech_event::REQUEST_BACKUP => {
                if !self.play(8.0, 0.0, 1 + h, 0) {
                    self.backup = Some(heli);
                }
            }
            speech_event::RESPONDING => self.responding = true,
            speech_event::ENTERING_PURSUIT => {
                self.play(8.0, 0.0, h, 0);
            }
            speech_event::LOSES_PLAYER => {
                self.play(2.0, 0.0, 5 + h, 0);
            }
            speech_event::BARRICADE => {
                self.play(4.0, 0.0, 6 + h, 0);
            }
            _ => {}
        }
    }

    /// FUN_001B9B34 with the sound manager's speech slot (0x206B38..0x206CF8). The slot: a loaded line starts once
    /// its delay (+4) is not above 0; until then the delay counts down by the frame step, and on the first frame it
    /// falls below 0.2 s with the beep byte set the beep is asked for (`SpeechFrame::beep`) and the byte cleared.
    /// Then busy while a line waits or plays (FUN_00205BC0 / FUN_00205C50); otherwise both timers count up. Nothing
    /// more while paused (+8). In career, offline, with the root's left state 3 (`CareerSpeech`): once per set-up the
    /// `upgrade` handler (FUN_001BA708) when more than 3 of the car config's part-change bits +0xD8 are set (the bits
    /// then cleared); else, once, with at least 15001 money a draw above 0.8 and a cap above the car's rating play
    /// the `cruise, can upgrade` pool (FUN_001BA5A0: gap 1, delay 0.5). Then a kept backup call is tried again (gap 4
    /// s) and the responding flag plays `responding_to_call` (gap 1 s), each cleared once it plays.
    fn update(&mut self, audio: &Audio, dt: f32) -> SpeechFrame {
        let mut out = SpeechFrame::default();
        if let Some(rx) = &self.loading
            && let Ok(result) = rx.try_recv()
        {
            self.loading = None;
            match result {
                Ok(sound) => self.ready = Some(sound),
                Err(e) => log::warn!("speech: {e:#}"),
            }
        }
        if self.loading.is_some() || self.ready.is_some() {
            if self.wait <= 0.0 {
                if let Some(sound) = self.ready.take() {
                    // Group 1 `Speech` is option category 1 (the Voice option), 2 `Player Car` category 3, 13 category 0 (SFX).
                    let volume = match self.mix {
                        1 => option_voice(),
                        2 => option_player_vehicle(),
                        _ => option_sfx(),
                    };
                    self.current = Some(audio.play_mixed(&sound, Group::Effects, self.mix, volume, 1.0, mc3_audio::stream_gains(), None));
                }
            } else {
                self.wait -= dt;
                if self.beep && self.wait < 0.2 {
                    out.beep = true;
                    self.beep = false;
                }
            }
        }
        let playing = self.loading.is_some() || self.ready.is_some() || self.current.is_some_and(|v| audio.is_playing(v));
        if playing {
            self.busy = true;
        } else {
            self.busy = false;
            out.idle = true;
            self.timers[0] += dt;
            self.timers[1] += dt;
        }
        if self.paused {
            return out;
        }
        if let Some(c) = self.career.filter(|c| c.left_state == 3) {
            if !self.upgrade_said && 3 < c.changed_bits.count_ones() {
                out.upgrade_line = true;
                self.upgrade_said = true;
            } else if !self.can_upgrade_said && 15001 <= c.money && 0.8 < self.rand.next() as f32 * 3.051_757_8e-5 && c.rating < c.cap {
                out.mix_start |= self.garage_line(garage_pool::CRUISE_CAN_UPGRADE, 1.0, 0.5);
                self.can_upgrade_said = true;
            }
        }
        if let Some(heli) = self.backup {
            if !self.busy && self.play(4.0, 0.0, 1 + if heli { 9 } else { 0 }, 0) {
                self.backup = None;
            }
            return out;
        }
        if self.responding && !self.busy && self.play(1.0, 0.0, 2, 0) {
            self.responding = false;
        }
        out
    }

    /// The garage handlers' shape (FUN_001BA5A0 / 618 / 690 / 708, FUN_001BA428): with the pool built and the speech
    /// volume (manager +0x14 → +0x0C) not 0, the `Speech` mix event starts (FUN_00206880(manager, 7); returned for
    /// the caller) and FUN_001BABF8(gap, delay, pool, channel 0).
    fn garage_line(&mut self, pool: usize, gap: f32, delay: f32) -> bool {
        if self.garage.get(pool).is_none_or(|p| p.songs.is_empty()) || option_voice() == 0.0 {
            return false;
        }
        self.play(gap, delay, 400 + pool, 0);
        true
    }
}

/// What a speech update asks of the sound manager.
#[derive(Default)]
struct SpeechFrame {
    /// `Hud_MC3:TWO_WAY_BEEP` on the manager's +0x28 voice (FUN_00207610, volume 1) when the speech volume is not 0.
    beep: bool,
    /// No group-1 sound playing or waiting at the update's start (the `Speech` mix event then ramps out).
    idle: bool,
    /// The `Speech` mix event's start.
    mix_start: bool,
    /// The `upgrade` handler FUN_001BA708 (event 0x33).
    upgrade_line: bool,
}

pub struct GameAudio {
    audio: Audio,
    /// The groups the game's pause holds ([`mute_on_pause`]).
    mute_on_pause: u16,
    /// The game's pause is on ([`GameAudio::set_paused`]).
    paused: bool,
    /// The player's car sounds (player 0's vehAudio).
    car: CarAudio,
    /// The other local players' car sounds (M-01: each local player's vehAudio is built as the player's, 0x50C7E0).
    local_cars: Vec<CarAudio>,
    /// The game's rand() for the effects (seed 0x6D5558 is shared by every caller; this one is the exhaust's own).
    music: Music,
    speech: Speech,
    upgrade_line_pending: bool,
    /// Fraction of a SCREAM tick carried to the next update.
    scream_accum: f32,
    /// The banks, kept for sounds loaded later (the ability's HUD sounds).
    banks: Banks,
    /// The ability HUD sounds (hudZoneMeter's FUN_0029A018 / FUN_0029A1C8 / FUN_0029A398): kind, start, loop, end
    /// tone sets, and whether the active state was on (the meter's +0x5C).
    ability: Option<(u8, ToneSet, ToneSet, ToneSet)>,
    /// One-shot HUD sounds by name (`Bank:SOUND`), loaded on first use.
    hud_sounds: HashMap<String, ToneSet>,
    /// The other local players' HUD splash voices, by (player, `bank:name`).
    splash_voices: HashMap<(usize, String), ToneSet>,
    /// The racers' powerup voices by (racer, voice): the name loaded and its set.
    powerup_voices: HashMap<(usize, u8), (String, ToneSet)>,
    /// The front-end voice's sound (`front_end`).
    front_end: Option<ToneSet>,
    /// The slipstream bar's last value (+0x64), for its meter sound.
    sst_last: f32,
    ability_on: bool,
    /// The sound manager's mix events +0x48 / +0x4C / +0x50 / +0x54 (`InTheZone`, `Agro`, `Roar` indexed by ability,
    /// then `PreRace`, `PostRace`).
    mix_events: Vec<crate::audio_mix::MixEvent>,
    /// The mix groups' last applied (volume, pitch).
    mix_state: [(f32, f32); 14],
    /// The sound manager's global reverb (+0x84..+0x9C, audio.md "Global reverb").
    reverb: crate::audio_reverb::GlobalReverb,
    /// Sound manager +0x70: the front end's sounds are loaded (FUN_002078D8 sets it, FUN_00207980 clears it).
    fe_bank: bool,
    /// DAT_00615710: the garage's sounds are loaded (FUN_00207700 / FUN_00207838).
    garage_bank: bool,
    /// DAT_0061624C, the opponents' pre-race hold (`set_pre_race`).
    pre_race: bool,
    /// The opponents' car sounds (Opponent Car group), by opponent.
    opponent_engines: Vec<CarAudio>,
    /// The prop types' record voices (city.md "Prop sounds"), by (source, type, slot, `bank:sound`).
    prop_voices: HashMap<(u8, usize, u8, String), PropVoice>,
    /// The `Impacts` mixer group's volume (volumegroup.mix `Impacts.Volume`) × the SFX option (category 0).
    impacts_volume: f32,
    /// The `PropWhooshBys` mixer group's volume (volumegroup.mix) × the SFX option (the props' slot-4 voices).
    whoosh_volume: f32,
    /// The traffic slots' voices (traffic.md "Traffic sounds"), by (slot, kind): the slot's binding generation, the
    /// sound's name, its tones and its last listener distance (Doppler, flag 8).
    traffic_voices: HashMap<(usize, crate::traffic_sound::Kind), (u32, String, ToneSet, Option<f32>)>,
    /// The traffic manager's siren with its last distance, and its reverb request (FUN_00209C20).
    traffic_siren: Option<(ToneSet, Option<f32>)>,
    traffic_siren_reverb: Option<(f32, f32, u32)>,
    /// The train segments' voices by (train, car, horn): name, sound, last listener distance (Doppler).
    train_voices: HashMap<(usize, usize, bool), (String, ToneSet, Option<f32>)>,
    /// The `Traffic` mixer group's volume (volumegroup.mix `Traffic.Volume`, group 8) × the SFX option.
    traffic_volume: f32,
    /// The traffic pools' impact tier voices, by (pool, tier): in the pack's default group `Default` (the voice fixup
    /// FUN_0044AFC0 takes DAT_0061932C, made by FUN_002064F8; not a mix-event group), `Default.Volume` × the SFX
    /// option.
    traffic_impacts: HashMap<(usize, usize), ToneSet>,
    default_volume: f32,
    /// The rain object's loop `rain:rain` (+0x1424; bank `rain`, group 7 `Ambient Effects`, manager +0x2C).
    rain: Option<ToneSet>,
    /// The `Ambient Effects` mixer group's volume (volumegroup.mix `AmbientEffects.Volume`) × the SFX option.
    ambient_volume: f32,
    groups: GroupVolumes,
    /// The options the levels above were made with (`sync_options`).
    options: Option<[f32; 4]>,
}

/// The mix groups 0..13 (FUN_00205EE0's order) by their `volumegroup.mix` block.
const MIX_BLOCKS: [&str; 14] = ["Music", "Speech", "PlayerCar", "OpponentCar", "CarImpacts", "Impacts", "HudAndCheckpoints", "AmbientEffects", "Traffic", "CityWalla", "Pause", "PlayerCarImpact", "Powerups", "PropWhooshBys"];

/// The groups whose `MuteOnPause` (+0x20, FUN_004501F0) is set, bit i for group i (every group but `Pause` in the
/// shipped file). Without the file none is held.
fn mute_on_pause(mix: Option<&mc3_assets::tune::Tune>) -> u16 {
    let Some(m) = mix else { return 0 };
    MIX_BLOCKS.iter().enumerate().filter(|(_, b)| m.bool(&format!("{b}.MuteOnPause"), false)).fold(0, |a, (i, _)| a | 1 << i)
}

/// `volumegroup.mix`'s `Volume` of the groups set by the manager, before the options.
struct GroupVolumes {
    music: f32,
    impacts: f32,
    whoosh: f32,
    traffic: f32,
    default: f32,
    ambient: f32,
    walla: f32,
}

impl GroupVolumes {
    fn load(root: &Path) -> GroupVolumes {
        let mix = mc3_assets::tune::Tune::load(root.join("tune").join("volumegroup.mix")).ok();
        let v = |name: &str| mix.as_ref().map_or(1.0, |m| m.f32(&format!("{name}.Volume"), 1.0));
        GroupVolumes { music: v("Music"), impacts: v("Impacts"), whoosh: v("PropWhooshBys"), traffic: v("Traffic"), default: v("Default"), ambient: v("AmbientEffects"), walla: v("CityWalla") }
    }
}

/// A prop type's positional voice (FUN_0044C388 embedded in its sound record) and where it last played.
struct PropVoice {
    set: ToneSet,
    /// The group's volume (`Impacts`, or `PropWhooshBys` for slot 4) × the SFX option.
    group: f32,
    position: glam::Vec3,
    volume: f32,
    near: f32,
    far: f32,
    exponent: f32,
    pitch: f32,
}

/// FUN_0044B270's gain for a positional voice: 1 within `near`, 0 from `far` on (also outside the range, +0x5C =
/// far²), else (1 − (d − near) / (far − near))^e.
pub fn positional_gain(distance: f32, near: f32, far: f32, exponent: f32) -> f32 {
    if distance <= near {
        1.0
    } else if far <= distance {
        0.0
    } else {
        (1.0 - (distance - near) / (far - near)).powf(exponent).clamp(0.0, 1.0)
    }
}

/// FUN_0044B6E8: a positional voice at `p` takes the listener (pan origin, distance origin, right) whose distance
/// origin is nearest (the first on a tie), and its distance and pan from that one.
pub fn nearest_listener(listeners: &[(glam::Vec3, glam::Vec3, glam::Vec3)], p: glam::Vec3) -> (f32, f32) {
    let mut best = listeners[0];
    for l in &listeners[1..] {
        if l.1.distance_squared(p) < best.1.distance_squared(p) {
            best = *l;
        }
    }
    (best.1.distance(p), listener_pan(best.0, best.1, best.2, p))
}

/// Per-frame car state the sounds follow.
#[derive(Clone, Debug, Default)]
pub struct CarSoundState {
    pub speed: f32,
    /// |body velocity| (m/s): the wind's speed input (FUN_002D1450).
    pub body_speed: f32,
    pub lateral_speed: f32,
    pub throttle: f32,
    /// Distance from the listener (camera) to the car, in metres.
    pub listener_distance: f32,
    /// The car's pan value from the listener ([`listener_pan`]).
    pub listener_pan: f32,
    /// Engine/drivetrain state from the ported car simulation, when it drives the car.
    pub drive: Option<DriveState>,
    /// Per-wheel tyre inputs from the ported simulation (skid +0x168, suspension, contact +0x171).
    pub wheels: Option<[WheelInput; 4]>,
    /// The burnout amount (car +0x150, the arcade layer's), read by the tyre model (audWheel +0x50, FUN_00570A88).
    pub burnout: f32,
    /// The car's fluid flag (buoyancy car +0x0C, FUN_00263588): the tyre surface sound forces id 6.
    pub in_fluid: bool,
    /// The ability (0 Zone, 1 Agro, 2 Roar), whether the meter is active (owner +0x118 = 3 with +0x11C the kind) and
    /// whether its value +0xFC is positive.
    pub ability: Option<(u8, bool, bool)>,
    /// The exhaust effect fired a flame since the last audio update (vehAudio +0x16).
    pub backfire_fired: bool,
    /// The nitro (0) or slipstream turbo (1) fired this frame (vehAudio +0x44).
    pub boost_fired: Option<u8>,
    /// HORN held.
    pub horn: bool,
    /// The hydraulics (car +0x18C) for the suspension sounds: whether FUN_00307928 runs them this frame (on, or a
    /// wheel moving), and per wheel the moving flag (+0x58..) and direction (+0x28..).
    pub hydraulics: Option<(bool, [bool; 4], [i32; 4])>,
    /// The air suspension (car +0x188) likewise: on or a wheel moving (+0x0D / +0x30..), moving, direction (+0x10..).
    pub air_ride: Option<(bool, [bool; 4], [i32; 4])>,
    /// Collision hits since the last sound update: (force, scraping), from `Car::impacts`.
    pub impacts: Vec<(f32, bool)>,
    /// The siren's on-flag set directly (an AI cop's path update, FUN_002D1AC8, on in the pursuit states 6 / 7);
    /// `None`: a player's horn toggles it.
    pub siren_on: Option<bool>,
}


/// FUN_00307A20 / FUN_00307B90 per wheel: a settled wheel's voice stops; a moving one plays tones[0] when its
/// direction is `rise`, tones[1] when it is −`rise`, started when stopped (the port stops a voice before switching
/// it to the other sample).
fn suspension_voices(audio: &Audio, voices: &mut [([ToneSet; 2], Option<usize>)], moving: [bool; 4], dir: [i32; 4], rise: i32, gain: f32) {
    for (k, (tones, current)) in voices.iter_mut().enumerate().take(4) {
        if !moving[k] {
            if let Some(c) = current.take() {
                tones[c].stop(audio);
            }
            continue;
        }
        let want = if dir[k] == rise {
            0
        } else if dir[k] == -rise {
            1
        } else {
            continue;
        };
        if *current != Some(want) {
            if let Some(c) = current.take() {
                tones[c].stop(audio);
            }
        }
        if !tones[want].playing(audio) {
            tones[want].stop(audio);
            tones[want].drive(audio, 1.0, gain, 1.0);
        }
        *current = Some(want);
    }
}

/// The car package name for a car argument: "../out/engine/vp_350z_04.glb" -> "vp_350z_04".
pub fn vp_name(car: &str) -> String {
    Path::new(car).file_stem().and_then(|s| s.to_str()).unwrap_or(car).to_lowercase()
}

/// The game's single `rand()` seed DAT_006D5558: a .bss word that the static initialiser at 0x41D598 sets to 1.
/// Every other store is an inlined LCG step (camera shake, debris, particles, exhaust smoke and backfire, music,
/// load screens, …) except the random-race generator's seed from the frame counter (0x316DC4), so every system
/// draws from one sequence.
static SHARED_SEED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// The shared `rand()` seed DAT_006D5558 now, and a store (the replay's interim restore, GU-122).
pub fn shared_seed() -> u32 {
    SHARED_SEED.load(std::sync::atomic::Ordering::Relaxed)
}
pub fn set_shared_seed(s: u32) {
    SHARED_SEED.store(s, std::sync::atomic::Ordering::Relaxed);
}

/// The game's `rand()` (MSVC-style LCG, seed at 0x6D5558): seed = seed·0x343FD + 0x269EC3, value = (seed >> 16) & 0x7FFF.
/// [`GameRand::shared`] draws from the game's one global seed; [`GameRand::new`] keeps a private seed (tests, and
/// the load-screen pick, see `play_loadscreen`).
pub struct GameRand(Option<u32>);

impl GameRand {
    pub fn new(seed: u32) -> GameRand {
        GameRand(Some(seed))
    }
    /// A handle on the shared seed DAT_006D5558.
    pub fn shared() -> GameRand {
        GameRand(None)
    }
    pub fn next(&mut self) -> u32 {
        let step = |s: u32| s.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
        let seed = match &mut self.0 {
            Some(s) => {
                *s = step(*s);
                *s
            }
            None => {
                use std::sync::atomic::Ordering::Relaxed;
                let s = step(SHARED_SEED.load(Relaxed));
                SHARED_SEED.store(s, Relaxed);
                s
            }
        };
        (seed >> 16) & 0x7FFF
    }
}

/// One car's player vehicle sounds (vehAudio built for a player, FUN_002CFB40 with the Player Car group).
struct CarAudio {
    engine: Option<EngineSound>,
    tyres: Option<TyreSound>,
    collisions: Option<CollisionSound>,
    /// Wind noise (audWind) and its loop.
    wind: Option<(engine_sound::WindAudio, ToneSet)>,
    /// Exhaust pop (audBackfire): model, pop voices, drone voices.
    backfire: Option<(engine_sound::Backfire, ToneSet, ToneSet)>,
    /// Gear-change sounds (audGearshift): model and one tone set per entry, sharing one voice (+0x1C).
    gearshift: Option<(engine_sound::Gearshift, Vec<ToneSet>, Option<usize>)>,
    /// Horn (audHorn, runtime vehAudio +0x64): volume and voice.
    horn: Option<(f32, ToneSet)>,
    /// The hydraulics' four wheel voices (vehAudio +0x70, FUN_00307890: +0x10..+0x1C), each with its rise / drop
    /// tones and the one it plays.
    hydraulic_voices: Vec<([ToneSet; 2], Option<usize>)>,
    /// The air suspension's four voices (the same object type with the AirRise / AirDrop samples).
    air_voices: Vec<([ToneSet; 2], Option<usize>)>,
    /// Siren (runtime vehAudio +0x78): data, voice, on-flag (+0x0C), and the horn's held flag at the last frame.
    siren: Option<(engine_sound::SirenAudio, ToneSet, bool)>,
    horn_held: bool,
    has_horn: bool,
    last_speed: f32,
    /// Collision hits waiting for the next 1/60 s sound step.
    pending_impacts: Vec<(f32, bool)>,
    /// Unstepped time for the per-frame (1/60 s) tyre and impact logic, so it runs at the game's rate whatever the
    /// render frame rate (PC-02).
    step_accum: f32,
    /// vehAudio +0x40: the boost sound list (FUN_0044FE78, sequential, built at 0x2D0034 from the HUD sound table
    /// +0x18 `kAudSfx_CarNitro` HUD_NITRO and +0xE0 `kAudSfx_SSTEngaged` HUD_SST_ENGAGE), the one playing and +0x15
    /// (the car has passed 1.34112 m/s since it started).
    boost_sounds: Vec<ToneSet>,
    boost_playing: Option<usize>,
    boost_passed: bool,
    /// The car's mixer group (FUN_002CFB40's group argument, passed to every voice: 2 `Player Car` for a player's car,
    /// 3 `Opponent Car` for an AI car) and that group's volume × the option.
    mix: u8,
    group_volume: f32,
    /// The gear-shift voice's volume and its listener distance at the last game frame (its Doppler, flag 8).
    shift_volume: f32,
    shift_distance: Option<f32>,
    /// vehAudio +0x17, the burnout latch of FUN_002D10F0, and its arming test: record +0x10 = 2 or a non-zero
    /// engine level (FUN_002D22F8: 0 for a single-level record, else min(4, carcfg +0x56 + +0x52)).
    burnout_latch: bool,
    burnout_armed: bool,
    /// The siren's reverb request this frame (FUN_00209C20: level, depth, type), for the sound manager.
    reverb_request: Option<(f32, f32, u32)>,
}

impl CarAudio {
    /// The car's vehAudio: a player's (`ai` false) or an AI car's (0x416940: group 3, +0x10 / +0x11 set).
    /// `levels` from the car's carcfg ([`engine_sound::AudioLevels`]).
    fn load(banks: &mut Banks, root: &Path, car: Option<&str>, ai: bool, levels: engine_sound::AudioLevels) -> CarAudio {
        let loaded = car.and_then(|c| {
            let vp = vp_name(c);
            EngineSound::load(banks, root, &vp, levels).map_err(|e| log::warn!("no engine sound: {e:#}")).ok()
        });
        let lv = loaded.as_ref().map_or(levels, |(_, va)| levels.for_audio(va));
        // vehAudio +0x30[min(carcfg +0x5E, 2)] (FUN_002D2418).
        let tyres = loaded.as_ref().and_then(|(_, va)| va.wheels.get(lv.tyres).cloned()).map(|w| TyreSound::new(w, banks, root));
        let collisions = loaded.as_ref().and_then(|(_, va)| va.impact.clone()).map(|i| CollisionSound::new(i, banks));
        let wind = loaded.as_ref().and_then(|(_, va)| va.wind.clone()).map(|w| {
            let tones = banks.tones(&w.sample, &w.bank_name);
            (w, tones)
        });
        // vehAudio +0x54[min(carcfg +0x53, 2)] (FUN_002D2448).
        let backfire = loaded.as_ref().and_then(|(_, va)| va.backfires.get(lv.backfire).cloned()).map(|b| {
            let pop = banks.tones(&b.upshift_sound_name, &b.bank_name);
            // Every pack and tune file leaves BackfireSoundName empty, so this voice never starts.
            let drone = banks.tones(&b.backfire_sound_name, &b.bank_name);
            (engine_sound::Backfire::new(b), pop, drone)
        });
        // vehAudio +0x48[min(carcfg +0x5A, 2)] (FUN_002D2478).
        let gearshift = loaded.as_ref().and_then(|(_, va)| va.gearshifts.get(lv.gearshift).cloned()).map(|g| {
            let tones = g.shifts.iter().map(|s| if s.sample.is_empty() { ToneSet { tones: Vec::new(), seq: None, mix: 2 } } else { banks.tones(&s.sample, &g.bank_name) }).collect();
            (engine_sound::Gearshift::new(g), tones, None)
        });
        // The horn voice (FUN_0056F8A8: Sample at Volume); an empty sample (90 of 94 packs) gives no sound.
        let horn = loaded.as_ref().and_then(|(_, va)| va.horn.clone()).filter(|h| !h.sample.is_empty()).map(|h| (h.volume, banks.tones(&h.sample, &h.bank_name)));
        // The hydraulics' suspension sounds (vehAudio +0x3C[2], the carcfg's HydraulicsState1 record; built for the
        // player, FUN_00307890: four voices at volume 1, +0x68).
        let hydraulic_voices = loaded
            .as_ref()
            .and_then(|(_, va)| if va.single_level { None } else { va.suspension.get(2).cloned().flatten() })
            .map(|s| (0..4).map(|_| ([banks.tones(&s.hydraulic_rise_sound, &s.bank_name), banks.tones(&s.hydraulic_drop_sound, &s.bank_name)], None)).collect())
            .unwrap_or_default();
        // The air suspension's (vehAudio +0x3C[1], `HydraulicsState0`).
        let air_voices = loaded
            .as_ref()
            .and_then(|(_, va)| if va.single_level { None } else { va.suspension.get(1).cloned().flatten() })
            .map(|s| (0..4).map(|_| ([banks.tones(&s.air_rise_sound, &s.bank_name), banks.tones(&s.air_drop_sound, &s.bank_name)], None)).collect())
            .unwrap_or_default();
        // A horn object exists in every pack (+0x64 is built when +0x1C is set), even with an empty sample.
        let has_horn = loaded.as_ref().is_some_and(|(_, va)| va.horn.is_some());
        let burnout_armed = loaded.as_ref().is_some_and(|(_, va)| va.kind == 2) || lv.engine != 0;
        // The siren (FUN_00209A80 / FUN_0044F0F0): starts off; volume +0x04, distances +0x18 / +0x1C.
        let siren = loaded.as_ref().and_then(|(_, va)| va.siren.clone()).map(|s| (s, banks.tones(engine_sound::SIREN_SAMPLE, "Sirens_Helicopt"), false));
        let engine = loaded.map(|(e, _)| e);
        let mut c = CarAudio { engine, tyres, collisions, wind, backfire, gearshift, horn, hydraulic_voices, air_voices, siren, horn_held: false, has_horn, last_speed: 0.0, pending_impacts: Vec::new(), step_accum: 0.0, boost_sounds: Vec::new(), boost_playing: None, boost_passed: false, mix: 2, group_volume: player_car_group_volume(), shift_volume: 0.0, shift_distance: None, burnout_latch: false, burnout_armed, reverb_request: None };
        if ai {
            c.mix = 3;
            c.group_volume = opponent_car_group_volume();
            if let Some(e) = &mut c.engine {
                e.set_group(3, opponent_car_group_volume());
                // FUN_002CF530(…, 1, 1, 0) from the AI setup (0x416974): +0x10 and +0x11 set.
                e.model.ai = true;
                e.model.no_duck = true;
            }
            if let Some(t) = &mut c.tyres {
                t.set_group(3, opponent_car_group_volume());
            }
            if let Some(x) = &mut c.collisions {
                x.set_group(3, opponent_car_group_volume());
            }
            let mut sets: Vec<&mut ToneSet> = Vec::new();
            if let Some((_, t)) = &mut c.wind {
                sets.push(t);
            }
            if let Some((_, a, b)) = &mut c.backfire {
                sets.push(a);
                sets.push(b);
            }
            if let Some((_, t, _)) = &mut c.gearshift {
                sets.extend(t.iter_mut());
            }
            if let Some((_, t)) = &mut c.horn {
                sets.push(t);
            }
            if let Some((_, t, _)) = &mut c.siren {
                sets.push(t);
            }
            for (pair, _) in c.hydraulic_voices.iter_mut().chain(c.air_voices.iter_mut()) {
                sets.extend(pair.iter_mut());
            }
            for t in sets {
                t.mix = 3;
            }
        }
        c
    }

    /// The parts FUN_002CFB40 builds only with one local player (session +0x50 = 1): the turbo +0x58, gear shift
    /// +0x68, backfire +0x6C, suspension +0x70 and wind +0x74 — none for any car in split-screen.
    fn split_screen(&mut self, audio: &Audio) {
        if let Some(e) = &mut self.engine {
            e.drop_turbo(audio);
        }
        if let Some((_, mut t)) = self.wind.take() {
            t.stop(audio);
        }
        if let Some((_, mut a, mut b)) = self.backfire.take() {
            a.stop(audio);
            b.stop(audio);
        }
        if let Some((_, mut t, _)) = self.gearshift.take() {
            for x in &mut t {
                x.stop(audio);
            }
        }
        for (mut pair, _) in self.hydraulic_voices.drain(..).chain(self.air_voices.drain(..)) {
            for x in &mut pair {
                x.stop(audio);
            }
        }
    }

    /// Stops every voice of the car.
    fn stop(&mut self, audio: &Audio) {
        if let Some(e) = &mut self.engine {
            e.stop(audio);
        }
        if let Some(t) = &mut self.tyres {
            t.stop(audio);
        }
        if let Some(c) = &mut self.collisions {
            c.stop(audio);
        }
        let mut sets: Vec<&mut ToneSet> = Vec::new();
        if let Some((_, t)) = &mut self.wind {
            sets.push(t);
        }
        if let Some((_, a, b)) = &mut self.backfire {
            sets.push(a);
            sets.push(b);
        }
        if let Some((_, t, _)) = &mut self.gearshift {
            sets.extend(t.iter_mut());
        }
        if let Some((_, t)) = &mut self.horn {
            sets.push(t);
        }
        if let Some((_, t, _)) = &mut self.siren {
            sets.push(t);
        }
        for (pair, _) in self.hydraulic_voices.iter_mut().chain(self.air_voices.iter_mut()) {
            sets.extend(pair.iter_mut());
        }
        sets.extend(self.boost_sounds.iter_mut());
        for t in sets {
            t.stop(audio);
        }
    }

    /// vt+0x0C FUN_002D0508, the vehAudio reset (from the owner reset FUN_0059AE78, e.g. a lost hookman's car): the
    /// siren (+0x78 vt+0x14 → FUN_0044F1C8: off, a `rand()` drawn for its unread +0x44, the voice stopped), the wind
    /// (+0x74 vt+0x24: stopped), the gear-shift (+0x68 FUN_002EC800), backfire (+0x6C FUN_00308CD0: both voices
    /// stopped; its gear record +0x14 / +0x18 feeds nothing) and suspension (+0x70 FUN_00307D00: the four voices
    /// stopped) objects, the turbo / exhaust / engine sets (vt+0x24 FUN_002EB748: state cleared, sample voices
    /// stopped), the tyres (+0x5C vt+0x24 FUN_0056FFB8), the impacts (+0x60 vt+0x14 FUN_0044E618: flags only, the
    /// voices play on), the horn (+0x64 vt+0x24: stopped), the boost index +0x44 = −1 (the car's `boost_fired`,
    /// cleared by the caller) and +0x15 = 0 (the boost list +0x40 keeps playing), +0x18 / +0x1C / +0x28 / +0x2C = 0,
    /// +0x30 = 2 and +0x17 = 0. The powerup voices +0x48 / +0x4C are `GameAudio`'s (`reset_racer`); the bike loop
    /// +0x7C has no shipped sounds (audio.md "Cheat-only bike loop").
    fn reset(&mut self, audio: &Audio) {
        if let Some((_, t, on)) = &mut self.siren {
            *on = false;
            GameRand::shared().next();
            if t.playing(audio) {
                t.stop(audio);
            }
        }
        if let Some((_, t)) = &mut self.wind {
            t.stop(audio);
        }
        if let Some((g, t, _)) = &mut self.gearshift {
            g.reset();
            t.iter_mut().for_each(|t| t.stop(audio));
        }
        if let Some((_, pop, drone)) = &mut self.backfire {
            pop.stop(audio);
            drone.stop(audio);
        }
        for (pair, _) in self.hydraulic_voices.iter_mut().chain(self.air_voices.iter_mut()) {
            pair.iter_mut().for_each(|t| t.stop(audio));
        }
        if let Some(e) = &mut self.engine {
            e.model.reset();
            e.stop(audio);
        }
        if let Some(t) = &mut self.tyres {
            t.model.reset();
            t.stop(audio);
        }
        if let Some(c) = &mut self.collisions {
            c.model.reset_flags();
        }
        if let Some((_, t)) = &mut self.horn {
            t.stop(audio);
        }
        self.boost_passed = false;
        self.burnout_latch = false;
    }

    /// The car's sound update: the engine each render frame, the rest once per 1/60 s game frame; returns the game
    /// frames run.
    /// The car's groups with the current options (`GameAudio::sync_options`).
    fn sync_group(&mut self) {
        let (volume, impacts) = match self.mix {
            3 => (opponent_car_group_volume(), opponent_car_group_volume()),
            _ => (player_car_group_volume(), player_car_impact_group_volume()),
        };
        self.group_volume = volume;
        if let Some(e) = &mut self.engine {
            e.group_volume = volume;
        }
        if let Some(t) = &mut self.tyres {
            t.group_volume = volume;
        }
        if let Some(c) = &mut self.collisions {
            c.group_volume = impacts;
        }
    }

    fn update(&mut self, audio: &Audio, banks: &mut Banks, car: &CarSoundState, dt: f32) -> usize {
        self.reverb_request = None;
        self.pending_impacts.extend(car.impacts.iter().copied());
        if let Some(engine) = &mut self.engine {
            engine.update(audio, car.speed, car.throttle, car.listener_distance, dt, car.drive);
        }
        // The tyre model (FUN_00570A88) and the impact update run once per game frame (1/60 s).
        self.step_accum = (self.step_accum + dt).min(0.25);
        let mut frames = 0;
        while crate::engine_sound::GAME_DT <= self.step_accum {
            self.step_accum -= crate::engine_sound::GAME_DT;
            self.frame_step(audio, banks, car);
            frames += 1;
        }
        frames
    }

    /// One 1/60 s game frame of the tyre sounds and the interim collision sounds.
    fn frame_step(&mut self, audio: &Audio, banks: &mut Banks, car: &CarSoundState) {
        // The voices these parts build (FUN_0044B008 / FUN_0044B0C8) keep the default distances (10 / 100 m: no
        // FUN_0044BC80 in their setups), follow the car (FUN_0044BD40) and play in the car's group.
        let near = engine_sound::attenuation(car.listener_distance, DEFAULT_NEAR, DEFAULT_FAR) * self.group_volume;
        if let Some(tyres) = &mut self.tyres {
            // FUN_002D10F0 (0x2D1208..0x2D12E0): a burnout of at least 1 (car-sim +0x150) on an armed car latches
            // +0x17; while latched, an upshift request (trans +0x18 = 1) with the burnout above 0.005 asks the tyres
            // for the release chirp (FUN_00570BE0(+0x5C, 1)) and unlatches, a downshift request unlatches.
            if 1.0 <= car.burnout && self.burnout_armed {
                self.burnout_latch = true;
            }
            if self.burnout_latch {
                match car.drive.map_or(0, |d| d.shift_request) {
                    1 if 0.005 < car.burnout => {
                        tyres.model.release_chirp = true;
                        self.burnout_latch = false;
                    }
                    1 | 0 => {}
                    _ => self.burnout_latch = false,
                }
            }
            // The carsim's wheel inputs; the fallback (slip from lateral speed, all wheels down) only serves a car
            // without a car-sim tune, and all 94 game cars have one (GU-03).
            let slip = car.lateral_speed.abs() / 8.0;
            let wheels = car.wheels.unwrap_or([WheelInput { slip, suspension: 0.0, contact: true, sound_id: -1, fx: 0 }; 4]);
            let x = self.engine.as_ref().map(|e| e.model.x).unwrap_or(0.0);
            tyres.update(audio, &wheels, car.speed.abs(), x, car.burnout, car.in_fluid, car.listener_distance);
        }
        if let Some(c) = &mut self.collisions {
            // Hits from the car's contact pairs (FUN_002D2CC8 → audImpact Hit; an infinite force is a blast's explode
            // result, FUN_002D1A68), then the update (FUN_002D1640).
            for (force, scraping) in self.pending_impacts.drain(..) {
                if force.is_infinite() {
                    c.model.explode();
                } else {
                    c.model.hit(force, scraping);
                }
            }
            c.update(audio, car.speed.abs(), car.listener_distance);
        }
        // Wind (FUN_00571298 via FUN_002D1450, once per frame).
        if let Some((w, tones)) = &mut self.wind {
            match w.volume(car.body_speed) {
                Some(v) => tones.drive(audio, v, near, 1.0),
                None => tones.stop(audio),
            }
        }
        // The boost sound (FUN_002D16B8, vehAudio +0x40): a fire writes +0x44 (nitro 0, slipstream 1), which plays list
        // entry +0x44 (the sequential list advances from +0x44 − 1: HUD_NITRO / HUD_SST_ENGAGE) at the car, 5 / 50 m
        // (DAT_00616244 / 48), volume 1, group 2; once the car has passed 1.34112 m/s (+0xB0) and dropped below it
        // again, the sound stops.
        {
            let c = &car;
            if self.boost_sounds.is_empty() {
                for n in ["Hud_MC3:HUD_NITRO", "Hud_MC3:HUD_SST_ENGAGE"] {
                    let mut set = banks.tones(n, "Hud_MC3");
                    set.mix = self.mix;
                    self.boost_sounds.push(set);
                }
            }
            let gain = engine_sound::attenuation(c.listener_distance, 5.0, 50.0) * self.group_volume;
            if let Some(k) = c.boost_fired {
                if let Some(i) = self.boost_playing.take() {
                    self.boost_sounds[i].stop(audio);
                }
                let i = k as usize;
                self.boost_sounds[i].drive(audio, 1.0, gain, 1.0);
                self.boost_playing = Some(i);
                self.boost_passed = false;
            } else if let Some(i) = self.boost_playing {
                let s = &mut self.boost_sounds[i];
                if s.playing(audio) {
                    s.update(audio, 1.0, gain, 1.0);
                    if !self.boost_passed && 1.34112 < c.body_speed {
                        self.boost_passed = true;
                    }
                    if self.boost_passed && c.body_speed < 1.34112 {
                        s.stop(audio);
                        self.boost_playing = None;
                    }
                } else {
                    self.boost_playing = None;
                }
            }
        }
        // Exhaust flame (FUN_002ED808; skipped for the viewed car while its body is hidden in the POV view,
        // FUN_002ED6C8) and the backfire voices (FUN_002D0FE0 → FUN_00308B28).
        if let (Some((b, pop, drone)), Some(d)) = (&mut self.backfire, car.drive) {
            // The exhaust effect (`ExhaustFx`, FUN_002ED808) sets vehAudio +0x16 when its trigger fires a flame.
            if car.backfire_fired {
                b.pending = true;
            }
            let out = b.audio_step(d.throttle, d.rpm, drone.playing(audio));
            if let Some(v) = out.pop {
                pop.stop(audio);
                pop.drive(audio, v, near, 1.0);
            }
            match out.drone {
                Some(true) => drone.drive(audio, 1.0, near, 1.0),
                Some(false) => drone.stop(audio),
                None => {}
            }
        }
        // Siren (FUN_002D1A78 toggle; FUN_00209C20 per frame from FUN_002D16B8): on → start when stopped, off → stop;
        // while on, a reverb request (ReverbFurthest + (ReverbClosest − ReverbFurthest) · the voice's gain +0x60,
        // capped at 1, as level and depth, type 4) to the sound manager.
        if let Some((s, tones, on)) = &mut self.siren {
            // An AI cop sets the flag directly (FUN_002D1AC8 from its path update); a player's horn toggles it.
            *on = car.siren_on.unwrap_or_else(|| engine_sound::horn_siren(car.horn, self.horn_held, self.has_horn, *on));
            if *on {
                let near = engine_sound::attenuation(car.listener_distance, s.near_dist, s.far_dist);
                self.reverb_request = Some(crate::audio_reverb::siren_request(s.reverb_furthest, s.reverb_closest, near));
                let gain = near * self.group_volume;
                if tones.playing(audio) {
                    tones.update(audio, s.volume, gain, 1.0);
                } else {
                    tones.drive(audio, s.volume, gain, 1.0);
                }
            } else if tones.playing(audio) {
                tones.stop(audio);
            }
        }
        self.horn_held = car.horn;
        // The hydraulics' sounds (FUN_00307928 → FUN_00307B90, per frame while on or a wheel moves): a settled wheel's
        // voice stops; a moving one plays HydraulicDropSound going down (−1) or HydraulicRiseSound going up (1),
        // started when stopped (vt+0x28 then vt+0x10).
        // The air suspension first (FUN_00307A20, while on or a wheel moves): AirRiseSound raising (−1), AirDropSound
        // lowering (1).
        if let Some((true, moving, dir)) = car.air_ride {
            suspension_voices(audio, &mut self.air_voices, moving, dir, -1, near);
        }
        if let Some((true, moving, dir)) = car.hydraulics {
            suspension_voices(audio, &mut self.hydraulic_voices, moving, dir, 1, near);
        }
        // Horn (FUN_002D1A78 sets +0x0C from the HORN bit; FUN_0056F938 via FUN_002D16B8): held → start when
        // stopped, released → stop.
        if let Some((volume, tones)) = &mut self.horn {
            if car.horn {
                if !tones.playing(audio) {
                    tones.stop(audio);
                    tones.drive(audio, *volume, near, 1.0);
                }
            } else if tones.playing(audio) {
                tones.stop(audio);
            }
        }
        // Gear-change sound (FUN_002D1070, gated by DAT_00616234 = 1). Its voice has Doppler without the doubling
        // (FUN_002EC840 sets flag 8; FUN_0044B270 recomputes it each frame from the distance change).
        let doppler = engine_sound::doppler(car.listener_distance, self.shift_distance.unwrap_or(car.listener_distance), false);
        self.shift_distance = Some(car.listener_distance);
        if let (Some((g, tones, current)), Some(d)) = (&mut self.gearshift, car.drive) {
            if let Some((i, volume)) = g.step(d.gear, crate::engine_sound::GAME_DT) {
                if let Some(c) = current.take() {
                    tones[c].stop(audio);
                }
                tones[i].drive(audio, volume, near, doppler);
                self.shift_volume = volume;
                *current = Some(i);
            } else if let Some(c) = *current {
                if tones[c].playing(audio) {
                    tones[c].update(audio, self.shift_volume, near, doppler);
                }
            }
        }
        self.last_speed = car.speed;
    }
}

impl GameAudio {
    /// The browser build: the next interleaved stereo frames at `rate` Hz.
    #[cfg(target_arch = "wasm32")]
    pub fn render_page(&self, out: &mut [f32], rate: f32) {
        self.audio.render_page(out, rate);
    }


    /// Plays a load-screen clip as the loader at 0x1AC3D0 does: `audio/loadscreen/<rand() % 18 + 1>.raw` at
    /// 24000 Hz. Its base volume is the sound manager's group 0 (`Music`, DAT_00619318 +0x10) getter vt+0x28
    /// (FUN_00208678): the group's level +0x10 (`volumegroup.mix` `Music.Volume`; 0 while muted on pause) × the Music
    /// option (category 2, the copy at 0x6F2CC0), read once here (`Audio::music_level`): the voice is in no group, so
    /// later changes do not move it. It loops until it is stopped. Returns the voice and its base volume; the fade is the
    /// caller's ([`crate::loadscreen::ClipFade`], `set_voice_volume`).
    pub fn play_loadscreen(&self, root: &Path, rand: &mut GameRand) -> Option<(mc3_audio::VoiceId, f32)> {
        let n = rand.next() % 18 + 1;
        let path = root.join("loadscreen").join(format!("{n}.raw"));
        match mc3_audio::load_raw_pcm(&path, 24000) {
            Ok(sound) => {
                log::info!("load-screen clip {}", path.display());
                let base = self.audio.music_level();
                Some((self.audio.play_mixed(&sound, mc3_audio::Group::Own, u8::MAX, base, 1.0, mc3_audio::CENTRE, None), base))
            }
            Err(e) => {
                log::warn!("load-screen audio: {e:#}");
                None
            }
        }
    }

    /// A voice's volume (pitch 1, centred), as the load-screen clip's fade sets it (FUN_003A15B8).
    pub fn set_voice_volume(&self, id: mc3_audio::VoiceId, volume: f32) {
        self.audio.set(id, volume, 1.0, mc3_audio::CENTRE);
    }

    /// Starts a movie soundtrack (music group: the movie player's own volume path is not traced).
    pub fn play_movie(&self, sound: &mc3_audio::Sound) -> mc3_audio::VoiceId {
        let id = self.audio.play(sound, mc3_audio::Group::Music, 1.0, 1.0, mc3_audio::CENTRE);
        // The movies' audio is not a sound manager voice: the player (FUN_003A29C0 → FUN_003A15C0) decodes it into
        // its ring buffer (vtable 0x62DE80) and sends it to the SPU2 through libsdr's sceSdRemote (FUN_00544A50,
        // called from 0x3A13F8 / 0x3A1940 / 0x3A1C30), so the sound manager's pause cannot hold it.
        self.audio.exempt_from_pause(id);
        id
    }

    /// The game's pause on the sound manager (DAT_00619958's request 1 FUN_001A73D0 and the pause menu's
    /// FUN_0033BD30 call vt+0x0C; request 2 FUN_001A74C8 and FUN_0033B2A8 call vt+0x10): every mix group with
    /// `MuteOnPause` holds (`Audio::set_pause_mask`). Applied on a change only.
    pub fn set_paused(&mut self, paused: bool) {
        if std::mem::replace(&mut self.paused, paused) != paused {
            self.audio.set_pause_mask(if paused { self.mute_on_pause } else { 0 });
        }
    }

    pub fn stop_voice(&self, id: mc3_audio::VoiceId) {
        self.audio.stop(id);
    }

    /// The audio options on every group's level. The game multiplies them in whenever it reads a level (the copy at
    /// 0x6F2CC0, FUN_00208678); here the levels are made again when an option changes (the options menu, a loaded
    /// profile).
    fn sync_options(&mut self) {
        let options = [option_sfx(), option_voice(), option_music(), option_player_vehicle()];
        if self.options == Some(options) {
            return;
        }
        self.options = Some(options);
        let [sfx, ..] = options;
        let g = &self.groups;
        self.audio.set_group_volume(Group::Music, g.music * option_music());
        self.impacts_volume = g.impacts * sfx;
        self.whoosh_volume = g.whoosh * sfx;
        self.traffic_volume = g.traffic * sfx;
        self.default_volume = g.default * sfx;
        self.ambient_volume = g.ambient * sfx;
        self.music.voice.walla_level = g.walla * sfx;
        for car in std::iter::once(&mut self.car).chain(&mut self.local_cars).chain(&mut self.opponent_engines) {
            car.sync_group();
        }
    }

    /// User volume sliders from the settings file.
    pub fn set_user_volumes(&self, master: f32, music: f32, effects: f32) {
        self.audio.set_user_volumes(master, music, effects);
    }

    /// `levels`: the player's carcfg upgrade levels for the car's sound records ([`engine_sound::AudioLevels`]).
    pub fn new(root: &Path, car: Option<&str>, city: Option<&str>, levels: engine_sound::AudioLevels) -> GameAudio {
        Self::with(Audio::new(), root, car, city, levels)
    }

    /// `city`: the city file prefix ("atlanta", "detroit", "sd", "tokyo"), for the city's surface bank.
    pub fn with(audio: Audio, root: &Path, car: Option<&str>, city: Option<&str>, levels: engine_sound::AudioLevels) -> GameAudio {
        let mute_on_pause = mute_on_pause(mc3_assets::tune::Tune::load(root.join("tune").join("volumegroup.mix")).ok().as_ref());
        // The mixer groups' levels from `tune/audio/volumegroup.mix` (class `mix`, FUN_004501F0: Volume +0x10);
        // `volumegroup.xmix` is not read by the game.
        let groups = GroupVolumes::load(root);
        let mut banks = Banks::new(root);
        banks.city = city.and_then(|c| c.chars().next()).map(|c| c.to_ascii_lowercase().to_string());
        let mut music = Music::new(root, 5, 0.0);
        if let Some(c) = music_city(root, city) {
            music.city = c;
        }
        let speech = Speech::new(root, city);
        // The manager's events (FUN_00205EE0 → FUN_00209D30 → FUN_0020A618: `tune/audio/mix/<name>.audeventdata`).
        // The nine slots of FUN_00205EE0 in order (audio.md "Event slots and triggers").
        let mix_events = ["InTheZone", "Agro", "Roar", "PreRace", "PostRace", "Frontend", "Garage", "Speech", "Explosion"]
            .iter()
            .map(|n| {
                let path = root.join("tune").join("mix").join(format!("{}.audeventdata", n.to_lowercase()));
                let data = crate::audio_mix::MixEventData::load(&path).unwrap_or_else(|e| {
                    log::warn!("mix event {n}: {e:#}");
                    Default::default()
                });
                crate::audio_mix::MixEvent::new(n, data)
            })
            .collect();
        let car = CarAudio::load(&mut banks, root, car, false, levels);
        let mut all = GameAudio { audio, car, local_cars: Vec::new(), music, speech, upgrade_line_pending: false, scream_accum: 0.0, banks, ability: None, hud_sounds: HashMap::new(), splash_voices: HashMap::new(), powerup_voices: HashMap::new(), front_end: None, sst_last: 0.0, ability_on: false, mix_events, mix_state: [(1.0, 1.0); 14], reverb: Default::default(), fe_bank: false, garage_bank: false, pre_race: false, opponent_engines: Vec::new(), prop_voices: HashMap::new(), impacts_volume: 0.0, whoosh_volume: 0.0, traffic_voices: HashMap::new(), traffic_siren: None, traffic_siren_reverb: None, train_voices: HashMap::new(), traffic_volume: 0.0, traffic_impacts: HashMap::new(), default_volume: 0.0, rain: None, ambient_volume: 0.0, groups, options: None, mute_on_pause, paused: false };
        all.sync_options();
        all
    }

    /// A prop sound: the type's record voice moved to the prop (FUN_0044BD40), put in its group (FUN_0044A868) and
    /// played (vt+0x10). The group is 5 `Impacts` (manager +0x24), but 13 `Prop Whoosh Bys` (+0x44) for the slot-4
    /// whoosh-by (FUN_0038D9C0). The activation sound (FUN_003887D8, `restart`) first stops it if playing (vt+0x20);
    /// the others play only when it is not; the slot-2 ambient voice (FUN_0038EA20) and the slot-3 effects voice
    /// (FUN_0038E968) are moved to the point even while playing. `source` keeps the city's and the race's types apart.
    /// With no listener the voice still starts, silent.
    pub fn play_prop(&mut self, source: u8, ev: &crate::props::SoundEvent, listeners: &[(glam::Vec3, glam::Vec3, glam::Vec3)]) {
        // An animation object's voice (`props::ANIM_SLOT`): one per prop; its end stop spares a flagged sound.
        let anim = matches!(ev.def.slot, crate::props::ANIM_SLOT | crate::props::ANIM_END_SLOT);
        let key = (source, ev.ty, if anim { crate::props::ANIM_SLOT } else { ev.def.slot }, ev.def.name.clone());
        if ev.def.slot == crate::props::ANIM_END_SLOT && self.banks.flagged(&ev.def.name, "Impacts_1") {
            return;
        }
        if anim && !ev.stop && !ev.restart || ev.tone == Some(crate::props::Tone::Move) {
            // FUN_0044BD40 alone: moved while it plays.
            if let Some(v) = self.prop_voices.get_mut(&key)
                && v.set.playing(&self.audio)
            {
                v.position = ev.position;
            }
            return;
        }
        if ev.stop {
            // FUN_0038E9D8: vt+0x20 when the voice is playing.
            if let Some(v) = self.prop_voices.get_mut(&key)
                && v.set.playing(&self.audio)
            {
                v.set.stop(&self.audio);
            }
            return;
        }
        let whoosh = ev.def.slot == 4;
        if !self.prop_voices.contains_key(&key) {
            let found = if anim { self.banks.find_tones(&ev.def.name, "Impacts_1") } else { None };
            let mut set = match found {
                Some(t) => t,
                None if anim => ToneSet { tones: Vec::new(), seq: None, mix: 2 },
                None => self.banks.tones(&ev.def.name, "Impacts_1"),
            };
            set.mix = if whoosh { 13 } else { 5 };
            let d = &ev.def;
            let group = if whoosh { self.whoosh_volume } else { self.impacts_volume };
            self.prop_voices.insert(key.clone(), PropVoice { set, group, position: ev.position, volume: d.volume, near: d.near, far: d.far, exponent: d.exponent, pitch: 1.0 });
        }
        let Some(v) = self.prop_voices.get_mut(&key) else { return };
        if !ev.restart && v.set.playing(&self.audio) {
            if matches!(ev.def.slot, 2 | 3) {
                v.position = ev.position;
            }
            return;
        }
        match ev.tone {
            Some(crate::props::Tone::Volume(x)) => v.volume = x,
            Some(crate::props::Tone::Pitch(x)) => v.pitch = x,
            _ => {}
        }
        v.position = ev.position;
        let (distance, pan) = if listeners.is_empty() { (f32::INFINITY, 0.0) } else { nearest_listener(listeners, ev.position) };
        let gain = positional_gain(distance, v.near, v.far, v.exponent) * v.group;
        v.set.stop(&self.audio);
        PLAY_PAN.with(|c| c.set(play_pan_degrees(pan)));
        v.set.drive(&self.audio, v.volume, gain, v.pitch);
        PLAY_PAN.with(|c| c.set(0));
    }

    /// The explosion pool's shared voice DAT_006145F4 (FUN_001C2B28: FUN_0044B008, a positional voice of the props'
    /// class, volume 1, rolloff 2, near / far 50 / 250 m (FUN_0044BC80), on `common.txt` entry 11 `kAudSfx_Explosion`
    /// (DAT_006B50C0 + 0x2C) formatted "%s:%s" with the HUD bank DAT_006B5178: `Hud_MC3:EXPLOSION`): each explosion
    /// started (FUN_001C2430) moves it to the origin (FUN_0044BD40), puts it in group 5 `Impacts` (FUN_0044A868 with
    /// manager +0x24) and plays it (vt+0x10). Its gain then follows the nearest listener with the prop voices'.
    pub fn play_explosion(&mut self, at: glam::Vec3, listeners: &[(glam::Vec3, glam::Vec3, glam::Vec3)]) {
        let key = (u8::MAX, 0, 0, "Hud_MC3:EXPLOSION".to_owned());
        if !self.prop_voices.contains_key(&key) {
            let mut set = self.banks.tones(&key.3, "Hud_MC3");
            set.mix = 5;
            self.prop_voices.insert(key.clone(), PropVoice { set, group: self.impacts_volume, position: at, volume: 1.0, near: 50.0, far: 250.0, exponent: 2.0, pitch: 1.0 });
        }
        let Some(v) = self.prop_voices.get_mut(&key) else { return };
        v.position = at;
        let (distance, pan) = if listeners.is_empty() { (f32::INFINITY, 0.0) } else { nearest_listener(listeners, at) };
        let gain = positional_gain(distance, v.near, v.far, v.exponent) * v.group;
        v.set.stop(&self.audio);
        PLAY_PAN.with(|c| c.set(play_pan_degrees(pan)));
        v.set.drive(&self.audio, v.volume, gain, 1.0);
        PLAY_PAN.with(|c| c.set(0));
    }

    /// Per frame: the playing prop voices' gain from the nearest listener (FUN_0044B6E8 → FUN_0044B270).
    pub fn update_props(&mut self, listeners: &[(glam::Vec3, glam::Vec3, glam::Vec3)]) {
        for v in self.prop_voices.values_mut() {
            let distance = if listeners.is_empty() { f32::INFINITY } else { nearest_listener(listeners, v.position).0 };
            let gain = positional_gain(distance, v.near, v.far, v.exponent) * v.group;
            v.set.update(&self.audio, v.volume, gain, v.pitch);
        }
    }


    /// Per frame: the traffic slots' voices (`traffic_sound`), each in group 8 `Traffic` (FUN_0044A868 with manager
    /// +0x30) at its car: gain from the nearest listener with the voice's radii and rolloff (FUN_0044B270), Doppler
    /// (flag 8), the pan re-sent. A slot bound to a new car frees its old voices (FUN_00215F40's destructors).
    pub fn update_traffic(&mut self, ts: &mut crate::traffic_sound::TrafficSound, listeners: &[(glam::Vec3, glam::Vec3, glam::Vec3)]) {
        // The impacts (FUN_0044E908): the tier voice restarted at the car (names without a bank in `Impacts_1`).
        for e in std::mem::take(&mut ts.impact_events) {
            let set = self.traffic_impacts.entry((e.pool, e.tier)).or_insert_with(|| {
                let mut t = self.banks.tones(&e.name, "Impacts_1");
                t.mix = u8::MAX;
                t
            });
            let (distance, pan) = if listeners.is_empty() { (f32::INFINITY, 0.0) } else { nearest_listener(listeners, e.position) };
            let gain = positional_gain(distance, e.near, e.far, 2.0) * self.default_volume;
            set.stop(&self.audio);
            PLAY_PAN.with(|c| c.set(play_pan_degrees(pan)));
            set.drive(&self.audio, e.volume, gain, 1.0);
            PLAY_PAN.with(|c| c.set(0));
        }
        ts.impact_playing.clear();
        for (&(pool, _), set) in &self.traffic_impacts {
            if ts.impact_playing.len() <= pool {
                ts.impact_playing.resize(pool + 1, false);
            }
            ts.impact_playing[pool] |= set.playing(&self.audio);
        }
        self.update_traffic_siren(&mut ts.siren, listeners);
        let mut seen = std::collections::HashSet::new();
        for (slot, generation, kind, v) in ts.voices() {
            seen.insert((slot, kind));
            let fresh = self.traffic_voices.get(&(slot, kind)).is_none_or(|(g, n, _, _)| *g != generation || *n != v.name);
            if fresh {
                if let Some((_, _, mut old, _)) = self.traffic_voices.remove(&(slot, kind)) {
                    old.kill(&self.audio);
                }
                let mut set = self.banks.tones(&v.name, "Ambient_a");
                log::debug!("traffic sound: slot {slot} {kind:?} {}", v.name);
                set.mix = 8;
                self.traffic_voices.insert((slot, kind), (generation, v.name.clone(), set, None));
            }
            let Some((_, _, set, last)) = self.traffic_voices.get_mut(&(slot, kind)) else { continue };
            let (distance, pan) = if listeners.is_empty() { (f32::INFINITY, 0.0) } else { nearest_listener(listeners, v.position) };
            // Flag 8's Doppler; the horn's 0x100 scales the distance change by 0.125 (FUN_0044B270 at 0x44B620).
            let scale = if kind == crate::traffic_sound::Kind::Horn { 0.125 } else { 1.0 };
            let doppler = if distance.is_finite() { (340.0 / ((distance - last.unwrap_or(distance)) * 60.0 * scale + 340.0)).clamp(0.125, 4.0) } else { 1.0 };
            *last = distance.is_finite().then_some(distance);
            if v.playing {
                let gain = positional_gain(distance, v.near, v.far, v.rolloff) * self.traffic_volume;
                PLAY_PAN.with(|c| c.set(play_pan_degrees(pan)));
                set.repan();
                set.drive(&self.audio, v.volume, gain, v.pitch * doppler);
                PLAY_PAN.with(|c| c.set(0));
            } else if set.playing(&self.audio) {
                set.stop(&self.audio);
            }
        }
        let gone: Vec<_> = self.traffic_voices.keys().filter(|k| !seen.contains(k)).copied().collect();
        for k in gone {
            if let Some((_, _, mut set, _)) = self.traffic_voices.remove(&k) {
                set.kill(&self.audio);
            }
        }
    }

    /// The emergency vehicles' siren (FUN_00216DB8 → FUN_0044F090, FUN_00209C20): in the `Traffic` group, with the
    /// default rolloff and flags 0x108 (Doppler, the distance change scaled by 0.125).
    fn update_traffic_siren(&mut self, siren: &mut crate::traffic_sound::Siren, listeners: &[(glam::Vec3, glam::Vec3, glam::Vec3)]) {
        let Some(at) = siren.position else {
            siren.gain = 0.0;
            if let Some((mut set, _)) = self.traffic_siren.take() {
                set.kill(&self.audio);
            }
            return;
        };
        let (distance, pan) = if listeners.is_empty() { (f32::INFINITY, 0.0) } else { nearest_listener(listeners, at) };
        let (set, last) = self.traffic_siren.get_or_insert_with(|| {
            let mut set = self.banks.tones(engine_sound::SIREN_SAMPLE, "Sirens_Helicopt");
            set.mix = 8;
            (set, None)
        });
        let doppler = if distance.is_finite() { (340.0 / ((distance - last.unwrap_or(distance)) * 60.0 * 0.125 + 340.0)).clamp(0.125, 4.0) } else { 1.0 };
        *last = distance.is_finite().then_some(distance);
        let (near, far) = crate::traffic_sound::Siren::RADII;
        siren.gain = positional_gain(distance, near, far, 2.0);
        if set.playing(&self.audio) {
            let (closest, furthest) = crate::traffic_sound::Siren::REVERB;
            self.traffic_siren_reverb = Some(crate::audio_reverb::siren_request(furthest, closest, siren.gain));
        }
        PLAY_PAN.with(|c| c.set(play_pan_degrees(pan)));
        set.repan();
        set.drive(&self.audio, 1.0, siren.gain * self.traffic_volume, doppler);
        PLAY_PAN.with(|c| c.set(0));
    }

    /// Per frame: the train segments' voices (trains.md "Sounds"; FUN_00213C08 per segment): each is placed at its
    /// segment and played whenever it is not playing (+0x6C = 1). Built by FUN_0044B008 (volume 1, rolloff 2,
    /// DAT_00619348) with flag 8 (Doppler) in the sound manager's +0x30 group, 8 `Traffic` (FUN_0044A868); gain from
    /// the nearest listener with the voice's radii (FUN_0044B270). Both shipped sounds keep their voice while silent
    /// (the `.td` flag 1), `TRAIN` a looping tone and `TRAIN_HORN` a sequenced loop with random gaps.
    pub fn update_trains(&mut self, voices: &[crate::trains::TrainVoice], listeners: &[(glam::Vec3, glam::Vec3, glam::Vec3)]) {
        const ROLLOFF: f32 = 2.0;
        let mut seen = std::collections::HashSet::new();
        for v in voices {
            seen.insert(v.key);
            if self.train_voices.get(&v.key).is_none_or(|(n, _, _)| *n != v.name) {
                if let Some((_, mut old, _)) = self.train_voices.remove(&v.key) {
                    old.kill(&self.audio);
                }
                let mut set = self.banks.tones(&v.name, "Ambient_a");
                set.mix = 8;
                self.train_voices.insert(v.key, (v.name.clone(), set, None));
            }
            let Some((_, set, last)) = self.train_voices.get_mut(&v.key) else { continue };
            let (distance, pan) = if listeners.is_empty() { (f32::INFINITY, 0.0) } else { nearest_listener(listeners, v.position) };
            let doppler = if distance.is_finite() { (340.0 / ((distance - last.unwrap_or(distance)) * 60.0 + 340.0)).clamp(0.125, 4.0) } else { 1.0 };
            *last = distance.is_finite().then_some(distance);
            let gain = positional_gain(distance, v.near, v.far, ROLLOFF) * self.traffic_volume;
            PLAY_PAN.with(|c| c.set(play_pan_degrees(pan)));
            set.repan();
            set.drive(&self.audio, 1.0, gain, v.pitch * doppler);
            PLAY_PAN.with(|c| c.set(0));
        }
        let gone: Vec<_> = self.train_voices.keys().filter(|k| !seen.contains(k)).copied().collect();
        for k in gone {
            if let Some((_, mut set, _)) = self.train_voices.remove(&k) {
                set.kill(&self.audio);
            }
        }
    }

    /// The rain loop (FUN_00564F30 at 0x565AD0): `Some(volume)` while a rain object is active, started when it is not
    /// playing (after FUN_0044A738's pan 2.0; the engine plays effects centred) and set to `volume` (FUN_0044A638)
    /// every update; `None` stops it (no rain object).
    pub fn rain_loop(&mut self, volume: Option<f32>) {
        match volume {
            Some(v) => {
                if self.rain.is_none() {
                    let mut set = self.banks.tones("rain:rain", "rain");
                    set.mix = 7;
                    self.rain = Some(set);
                }
                if let Some(set) = &mut self.rain {
                    set.drive(&self.audio, v, self.ambient_volume, 1.0);
                }
            }
            None => {
                if let Some(mut set) = self.rain.take() {
                    set.kill(&self.audio);
                }
            }
        }
    }

    /// FUN_001A4360's stream part and the slot update: the music manager (FUN_001ADEC8), the walla (FUN_001BD108:
    /// nothing unless FUN_00208090 passes) for player 0 (its car, or the menus' camera), then
    /// the slot both share (FUN_00206B00). The inside lists follow the player's tyre SndFx (audWheel +0x68,
    /// FUN_002D1C48). Not called while paused (the manager's +0x75, set by its pause FUN_002074D0).
    pub fn update_streams(&mut self, walla: Option<&mut crate::walla::CityWalla>, player: Option<crate::walla::WallaPlayer>, dt: f32) {
        self.sync_options();
        self.music.update(&self.audio, dt);
        let gate = self.music.gate();
        if let Some(walla) = walla.filter(|_| gate.walla) {
            let inside = self.car.tyres.as_ref().is_some_and(|t| t.model.surface.fx != 0);
            let player = player.map(|p| crate::walla::WallaPlayer { inside: p.point.is_none() && inside, ..p });
            let Music { slot, voice, .. } = &mut self.music;
            let mut voice = voice.with(&self.audio);
            let state = crate::walla::SlotState { playing: slot.playing(WALLA, &voice), busy: slot.busy(WALLA) };
            let frame = walla.update(player, state, &mut GameRand::shared());
            // DAT_0061934C +0x380 vt+0x2C(7, v): the record's value goes out at the flush (FUN_0044C978 → IOP command
            // 0x1015 → SCREAM export 88: global register 7, byte 0x10E6E).
            mc3_audio::scream::GLOBALS.lock().unwrap().regs[6] = frame.register;
            for call in frame.calls {
                match call {
                    crate::walla::SlotCall::Start(name) => slot.start(WALLA, &name, gate),
                    crate::walla::SlotCall::Queue(name) => slot.queue(WALLA, &name, gate),
                }
            }
            slot.set_volume(frame.volume, WALLA, gate, &mut voice);
        }
        self.music.update_slot(&self.audio);
    }

    /// FUN_001BCDE8 (the session reset FUN_001A43E8): FUN_001BCE30 sets register 7 to 0 and stops channel 2
    /// (FUN_00205A78(mgr, 2, 0): only while the walla owns the slot); the colour becomes −1.
    pub fn walla_reset(&mut self, walla: &mut crate::walla::CityWalla) {
        mc3_audio::scream::GLOBALS.lock().unwrap().regs[6] = 0;
        let gate = self.music.gate();
        self.music.slot.stop(WALLA, false, gate, &mut self.music.voice.with(&self.audio));
        walla.reset();
    }

    /// The exhaust flame timer this frame's spawn loop starts from (FUN_002ED808 +0x78), for the flame particles.
    /// FUN_002D0170(x, on): `PreRace` (event 3) starts (FUN_00206880, unless already in state 0 / 1) while an opponent
    /// is held before its start (FUN_004031D0) and stops (FUN_002068D8, from state 0) once it races (FUN_00403450).
    pub fn set_pre_race(&mut self, on: bool) {
        self.pre_race = on;
        if let Some(e) = self.mix_events.get_mut(3) {
            if on { e.start() } else { e.stop() }
        }
    }

    /// The music channel (DAT_006144D0, the options spinner FUN_001AD8E8; 5 `All_Cities` by default): the manager's
    /// lists are reloaded for it and, as FUN_001AD8E8 does (FUN_00205A78(mgr, 0, 0)), the playing song stops; the
    /// update then picks from the new race list.
    pub fn set_music_channel(&mut self, channel: usize) {
        let root = self.music.root.clone();
        self.music.stop(&self.audio, false);
        let enabled = self.music.enabled;
        let city = std::mem::take(&mut self.music.city);
        let old = std::mem::replace(&mut self.music, Music::new(&root, channel, 0.0));
        (self.music.slot, self.music.voice, self.music.on) = (old.slot, old.voice, old.on);
        self.music.enabled = enabled;
        self.music.city = city;
    }

    /// FUN_001A43E8 → FUN_001AD2A0, the music manager's session reset at a race (re)load: the song on channel 0
    /// stops (FUN_00205A78), a running `PostRace` (event 4) goes off at once (FUN_00206940 / FUN_00206910), the
    /// list is the channel's race list again and +0xC, +7, +8, +0x10 are cleared.
    pub fn music_race_start(&mut self) {
        self.music.stop(&self.audio, false);
        self.music.hold = 0.0;
        self.music.menus = false;
        if let Some(e) = self.mix_events.get_mut(4).filter(|e| e.state <= 1) {
            e.reset();
        }
        self.music.playlist = self.music.race.clone();
        self.music.quiet = false;
    }

    /// Music event 2 (FUN_001BE628 → FUN_001ADD88(0)): the front end's list `frontend` starts.
    pub fn music_front_end(&mut self) {
        self.music.enter_list(&self.audio, "frontend");
    }

    /// FUN_002078D8, the front-end entry's sound set-up (FUN_001BE628): unless +0x70 is already set, the `Frontend`
    /// mix event (5: group 8 `Traffic` down to 0.009 over 0.2 s) starts and the `Hud_MC3_FE` bank loads (the port
    /// picks the bank by the front end, `App::update`).
    pub fn front_end_sounds(&mut self) {
        if !self.fe_bank {
            self.fe_bank = true;
            if let Some(e) = self.mix_events.get_mut(5) {
                e.start();
            }
        }
    }

    /// FUN_00207980, the front-end leave's (FUN_001BE9A0): with +0x70 set, the bank goes, +0x70 = 0 and `Frontend`
    /// ramps out.
    pub fn front_end_sounds_off(&mut self) {
        if self.fe_bank {
            self.fe_bank = false;
            if let Some(e) = self.mix_events.get_mut(5) {
                e.stop();
            }
        }
    }

    /// FUN_001B91F8 (from the speech set-up FUN_001B9778 in career, offline, when the race type is 1 `find_hook`):
    /// for each open race in the session's city and each put-aside race of purpose 2 with a hookman (`hookmen`:
    /// (city, hookman, name) with the name from the city's hookman list), the pool `narrator/prerace_<name>`; a pool
    /// that does not load is dropped.
    pub fn load_hookman_speech(&mut self, hookmen: &[(i32, i32, String)]) {
        let dir = self.speech.root.join("tune").join("playlist").join("narrator");
        self.speech.hookmen = hookmen
            .iter()
            .filter_map(|(city, hookman, name)| {
                let text = mc3_assets::overlay::read_to_string(dir.join(format!("prerace_{}.play", name.to_lowercase()))).ok()?;
                Some((*city, *hookman, Playlist::parse(&text)))
            })
            .collect();
        log::info!("speech: {} hookman pre-race pools", self.speech.hookmen.len());
    }

    /// FUN_001B88B8 (the end of the speech set-up FUN_001B9778): with a narrator name (+0xE4, FUN_001B88B0: a
    /// tournament's `AudioAnnounce`, set at its activation), the pool +0xE0 from `narrator/<name>` (0x63B267).
    pub fn load_narrator_speech(&mut self, name: Option<&str>) {
        let dir = self.speech.root.join("tune").join("playlist").join("narrator");
        self.speech.narrator = name.and_then(|n| mc3_assets::overlay::read_to_string(dir.join(format!("{}.play", n.to_lowercase()))).ok()).map(|t| Playlist::parse(&t));
        log::info!("speech: narrator pool {name:?} ({} lines)", self.speech.narrator.as_ref().map_or(0, |p| p.songs.len()));
    }

    /// Event 0x35 (FUN_001B8938): with the narrator pool +0xE0 and the speech volume (manager +0x14 → +0x0C) not 0,
    /// the `Speech` mix event (FUN_00206880(manager, 7)) and FUN_001BABF8(gap −1, delay 0.75, …, channel 0).
    pub fn narrator_speech(&mut self) {
        if self.speech.narrator.is_none() || option_voice() == 0.0 {
            return;
        }
        self.speech_mix_start();
        self.speech.play(-1.0, 0.75, NARRATOR_POOL, 0);
    }

    /// Event 0x34 (FUN_001BA4D0, city and hookman): the first matching hookman pool; when the speech volume (manager
    /// +0x14 → +0x0C) is not 0, the `Speech` mix event (FUN_00206880(manager, 7)) and FUN_001BABF8(gap 1.0, delay
    /// 0.5, …, channel 0).
    pub fn hookman_speech(&mut self, city: i32, hookman: i32) {
        let Some(k) = self.speech.hookmen.iter().position(|(c, h, _)| (*c, *h) == (city, hookman)) else { return };
        if option_voice() == 0.0 {
            return;
        }
        self.speech_mix_start();
        self.speech.play(1.0, 0.5, 200 + k, 0);
    }

    /// Event 0x24 (FUN_001BA158), a pedestrian's dive: when player 0's car speed (+0xB0) lies within
    /// DAT_00614504 = 10 and DAT_00614508 = 125 mph (× 0.44704), FUN_001BABF8(2.0, 0, …, channel 1) on the table at
    /// +0x38: the `_quick` pool (+4) above DAT_0061450C = 85 mph, the female pools (+0x20) for a female type. No mix
    /// event, no volume test.
    pub fn ped_speech(&mut self, female: bool, speed: f32) {
        self.speech.ped(female, speed);
    }

    /// The garage's shown car leaves: its class's stream in the speech slot (FUN_00332090).
    pub fn garage_drive_out(&mut self, class: &str) {
        self.speech.garage_drive_out(&self.audio, class);
    }

    /// The `Speech` mix event's start (FUN_00206880(manager, 7)), which the narrator (0x35, FUN_001B8938), garage
    /// (0x1F, 0x2F..0x31, 0x33), pre-race (0x34) and race-result (0x32, a win) speech handlers run before their line
    /// when the speech volume (manager +0x14 → +0x0C) is not 0; the cop lines and the pre-race chatter do not.
    pub fn speech_mix_start(&mut self) {
        if let Some(e) = self.mix_events.get_mut(7) {
            e.start();
        }
    }

    /// The `Explosion` mix event (8) after the look-back update FUN_00515C80 (0x5166A4): with sound on, the
    /// player's second slow-motion warper (+0x2C8, started by the special cameras' path, FUN_0051C190) in state 0
    /// (rising) starts it unless it runs (FUN_00206940: state 0 / 1), in state 1 (falling) a running one ramps out.
    pub fn explosion_warp(&mut self, warper_state: u8) {
        let Some(e) = self.mix_events.get_mut(8) else { return };
        match warper_state {
            0 => e.start(),
            1 => e.stop(),
            _ => {}
        }
    }

    /// FUN_00207700 (garage entry FUN_001BE2B0): unless +0x70 is set, DAT_00615710 = 1, the `Garage` mix event (6)
    /// starts and the garage banks load; FUN_00207838 (leave) undoes it while DAT_00615710 is set.
    pub fn garage_sounds(&mut self, on: bool) {
        if on && !self.fe_bank && !self.garage_bank {
            self.garage_bank = true;
            if let Some(e) = self.mix_events.get_mut(6) {
                e.start();
            }
        } else if !on && self.garage_bank {
            self.garage_bank = false;
            if let Some(e) = self.mix_events.get_mut(6) {
                e.stop();
            }
        }
    }

    /// Music event 0 (the garage state's entry FUN_001BE2B0 → FUN_001ADC58): the `garage` list starts.
    pub fn music_garage(&mut self) {
        self.music.enter_list(&self.audio, "garage");
    }

    /// Music event 6 (FUN_001ADD88(1)): the race editor's list `raceeditor` starts.
    #[allow(dead_code, reason = "the race editor comes with G-07")]
    pub fn music_race_editor(&mut self) {
        self.music.enter_list(&self.audio, "raceeditor");
    }

    /// Music events 3 (front-end leave, FUN_001BE9A0) and 1 (garage leave, FUN_001BE4C8).
    /// A race or the garage is left for a load.
    pub fn music_fade_out(&mut self) {
        self.music.fade_out();
    }

    pub fn music_fade_step(&mut self, dt: f32) {
        self.music.fade_step(&self.audio, dt);
        self.music.update_slot(&self.audio);
    }

    pub fn music_leave_list(&mut self) {
        self.music.leave_list(&self.audio);
    }

    /// The streams' update alone, for states without a race (the front end's world update FUN_001A32B0).
    pub fn update_music(&mut self, walla: Option<&mut crate::walla::CityWalla>, player: Option<crate::walla::WallaPlayer>, dt: f32) {
        self.update_streams(walla, player, dt);
        self.update_mix(dt);
        self.step_clock(dt);
    }

    /// A mix group's current (volume, pitch) factors (tests).
    #[cfg(test)]
    pub fn mix_factors(&self, group: usize) -> (f32, f32) {
        self.mix_state[group]
    }

    /// The current list's song count (tests).
    #[cfg(test)]
    pub fn music_list_len(&self) -> usize {
        self.music.playlist.songs.len()
    }

    /// Audio event 10 (race state 6's enter FUN_003EE308 → FUN_001AD350): the race-over stinger and list, and `PostRace` (event 4,
    /// FUN_00206880) starts.
    pub fn race_over(&mut self, won: bool) {
        self.music.race_over(&self.audio, won);
        if let Some(e) = self.mix_events.get_mut(4) {
            e.start();
        }
    }

    /// How many opponents have an engine sound slot.
    /// Plays a HUD sound once from its start (the sound object's vt+0x20 stop then vt+0x10 play), in mix group 6
    /// `Hud And Checkpoints` (the sound manager's +0x28 group the splash objects take, FUN_0044A868).
    pub fn play_hud(&mut self, name: &str) {
        if !self.hud_sounds.contains_key(name) {
            let mut set = self.banks.tones(name, "Hud_MC3");
            set.mix = 6;
            self.hud_sounds.insert(name.to_owned(), set);
        }
        if let Some(set) = self.hud_sounds.get_mut(name) {
            set.stop(&self.audio);
            set.drive(&self.audio, 1.0, 1.0, 1.0);
        }
    }

    /// A front-end sound (the menus' common.txt `UI_*` entries) in `bank`: the front end's `Hud_MC3_FE` (FUN_002078D8,
    /// on entering the front end FUN_001BE628) or the race's HUD bank. The menus bind their sound objects to the
    /// sound manager's +0x38, mix group 10 `Pause` (FUN_0044A868); like [`Self::play_hud`], played at the voice level.
    /// The career map's opening (FUN_0026ED40 → FUN_00207068 on the sound manager, frontend.md "Sounds"): the stream
    /// slot +0x0C's voice (channel 1: the speech lines) is paused (vt+0x18), and every other live voice but the two
    /// slots' (+0x08: the music or the walla) is stopped (vt+0x20). The loops' owners start theirs again as they do
    /// after any stop.
    pub fn map_open(&mut self) {
        let keep: Vec<_> = [self.music.voice.id(), self.speech.current].into_iter().flatten().collect();
        self.audio.stop_all_except(&keep);
        if let Some(id) = self.speech.current {
            self.audio.pause(id);
        }
    }

    /// The career map's closing (FUN_00207108): the slot +0x0C's voice resumes (vt+0x1C).
    pub fn map_close(&mut self) {
        if let Some(id) = self.speech.current {
            self.audio.resume(id);
        }
    }

    pub fn play_menu(&mut self, bank: &str, name: &str) {
        let key = format!("{bank}:{name}");
        if !self.hud_sounds.contains_key(&key) {
            let mut set = self.banks.tones(&key, bank);
            set.mix = 10;
            self.hud_sounds.insert(key.clone(), set);
        }
        if let Some(set) = self.hud_sounds.get_mut(&key) {
            set.stop(&self.audio);
            set.drive(&self.audio, 1.0, 1.0, 1.0);
        }
    }

    /// A powerup object's sound (`Powerups:<name>`, FUN_002F11A8: the object's emitter +0xC0, built in the base
    /// FUN_002F1060 on the sound manager's +0x28 group, 6 `Hud And Checkpoints`, volume 1): one voice per name,
    /// restarted.
    pub fn play_powerup(&mut self, name: &str) {
        if !self.hud_sounds.contains_key(name) {
            let bank = name.split(':').next().unwrap_or("Powerups");
            let mut set = self.banks.tones(name, bank);
            set.mix = 6;
            self.hud_sounds.insert(name.to_owned(), set);
        }
        if let Some(set) = self.hud_sounds.get_mut(name) {
            set.stop(&self.audio);
            set.drive(&self.audio, 1.0, 1.0, 1.0);
        }
    }

    /// A racer's powerup voice (vehAudio +0x48 = 0, +0x4C = 1; plain voices at the car, 5 / 40 m, in the sound
    /// manager's +0x40 group, 12 `Powerups`, set up at the end of FUN_002CFB40): FUN_002D1AE0 moves voice 0 to the car
    /// and plays `name` on it; FUN_002D1B50 stops voice 0 first (skipped when its +0x6C "finished" byte is 1, a silent voice), then plays on
    /// voice 1. The gain is taken from the nearest listener when played.
    pub fn play_car_powerup(&mut self, car: usize, voice: u8, name: &str, at: glam::Vec3, listeners: &[(glam::Vec3, glam::Vec3, glam::Vec3)]) {
        if voice == 1 {
            if let Some((_, set)) = self.powerup_voices.get_mut(&(car, 0)) {
                set.stop(&self.audio);
            }
        }
        if self.powerup_voices.get(&(car, voice)).is_none_or(|(n, _)| n != name) {
            let bank = name.split(':').next().unwrap_or("Powerups").to_owned();
            let mut set = self.banks.tones(name, &bank);
            set.mix = 12;
            if let Some((_, old)) = self.powerup_voices.insert((car, voice), (name.to_owned(), set)) {
                let mut old = old;
                old.stop(&self.audio);
            }
        }
        let (distance, pan) = if listeners.is_empty() { (f32::INFINITY, 0.0) } else { nearest_listener(listeners, at) };
        let gain = engine_sound::attenuation(distance, 5.0, 40.0);
        let set = &mut self.powerup_voices.get_mut(&(car, voice)).unwrap().1;
        set.stop(&self.audio);
        PLAY_PAN.with(|c| c.set(play_pan_degrees(pan)));
        set.drive(&self.audio, 1.0, gain, 1.0);
        PLAY_PAN.with(|c| c.set(0));
    }

    /// A splash sound of local player `player`'s HUD (FUN_00297090: the splash's own sound object, FUN_00449AF8 built
    /// in each HUD manager's splash, stopped vt+0x20 and played vt+0x10). Player 0's are [`Self::play_hud`]'s voices;
    /// every other player's HUD has its own, so the same message on two HUDs plays twice.
    pub fn play_splash(&mut self, player: usize, name: &str) {
        if player == 0 {
            return self.play_hud(name);
        }
        let key = (player, name.to_owned());
        if !self.splash_voices.contains_key(&key) {
            let mut set = self.banks.tones(name, "Hud_MC3");
            set.mix = 6;
            self.splash_voices.insert(key.clone(), set);
        }
        if let Some(set) = self.splash_voices.get_mut(&key) {
            set.stop(&self.audio);
            set.drive(&self.audio, 1.0, 1.0, 1.0);
        }
    }

    /// The sound manager's front-end voice (+0x6C; FUN_00207610 / FUN_002076D0): one sound at a time, `bank:name`.
    pub fn front_end(&mut self, sound: Option<&str>) {
        if let Some(mut prev) = self.front_end.take() {
            prev.stop(&self.audio);
        }
        if let Some(name) = sound {
            let mut set = self.banks.tones(name, "Hud_MC3_GARAGE");
            set.mix = 6;
            set.drive(&self.audio, 1.0, 1.0, 1.0);
            self.front_end = Some(set);
        }
    }

    /// A HUD sound's vt+0x20: stop it (when loaded).
    /// The song-title string ids queued since the last call (HUD splash 24, FUN_001ADA78).
    pub fn take_music_titles(&mut self) -> Vec<String> {
        std::mem::take(&mut self.music.titles)
    }

    pub fn stop_hud(&mut self, name: &str) {
        if let Some(set) = self.hud_sounds.get_mut(name) {
            set.stop(&self.audio);
        }
    }

    /// The slipstream bar's two sounds (FUN_0028C6C8; the setup FUN_0028C3B0 builds them from the HUD sound table
    /// DAT_006B50C0 +0xE4 / +0xE8 = `kAudSfx_SSTMeter` `HUD_SST_METER` and `kAudSfx_SSTMeter_Full`
    /// `HUD_SST_FULL_ALERT`, group 6). `turbo`: the car has a slipstream turbo and no burnout (else both stop);
    /// `ready`: it can fire (then the full alert plays, restarted whenever it ends, while the value is ≥ 1; otherwise
    /// it stops). Above 0.1 and below 1 the meter plays at volume value (× 0.5 while falling) and pitch 2·value + 1,
    /// and stops otherwise.
    pub fn slipstream_meter(&mut self, value: f32, ready: bool, turbo: bool) {
        let get = |me: &mut GameAudio, name: &str| {
            if !me.hud_sounds.contains_key(name) {
                let mut set = me.banks.tones(name, "Hud_MC3");
                set.mix = 6;
                me.hud_sounds.insert(name.to_owned(), set);
            }
        };
        let (meter, full) = ("Hud_MC3:HUD_SST_METER", "Hud_MC3:HUD_SST_FULL_ALERT");
        get(self, meter);
        get(self, full);
        let audio = &self.audio;
        let last = self.sst_last;
        self.sst_last = value;
        if !turbo {
            for n in [meter, full] {
                if let Some(s) = self.hud_sounds.get_mut(n) {
                    if s.playing(audio) {
                        s.stop(audio);
                    }
                }
            }
            return;
        }
        if let Some(f) = self.hud_sounds.get_mut(full) {
            if ready {
                if 1.0 <= value && !f.playing(audio) {
                    f.drive(audio, 1.0, 1.0, 1.0);
                }
            } else if f.playing(audio) {
                f.stop(audio);
            }
        }
        if 0.1 < value && value < 1.0 {
            if let Some(m) = self.hud_sounds.get_mut(meter) {
                let vol = if value < last { value * 0.5 } else { value };
                m.drive(audio, vol, 1.0, value * 2.0 + 1.0);
            }
            if let Some(f) = self.hud_sounds.get_mut(full) {
                if f.playing(audio) {
                    f.stop(audio);
                }
            }
        } else if let Some(m) = self.hud_sounds.get_mut(meter) {
            if m.playing(audio) {
                m.stop(audio);
            }
        }
    }

    /// A race or front-end load: every car's vehAudio is built again with its car (FUN_002CFB40), so none keeps the
    /// last race's car or state, and the city's music and speech lists follow the scene. (The engine sounds draw on
    /// the simulation's seed, so an Instant Replay needs them as fresh as the recorded race had them.)
    pub fn cars_loaded(&mut self, car: Option<&str>, city: Option<&str>, levels: engine_sound::AudioLevels) {
        self.clear_opponents();
        for mut c in self.local_cars.drain(..) {
            c.stop(&self.audio);
        }
        self.car.stop(&self.audio);
        let root = self.banks.root.clone();
        self.car = CarAudio::load(&mut self.banks, &root, car, false, levels);
        log::info!("car sounds: {} in {}", car.unwrap_or("none"), city.unwrap_or("no city"));
        if let Some(c) = music_city(&root, city).filter(|c| *c != self.music.city) {
            (self.speech.pools, self.speech.peds) = Speech::city_lines(&root, Some(&c));
            self.music.city = c;
        }
    }

    pub fn opponent_count(&self) -> usize {
        self.opponent_engines.len()
    }

    /// Loads an AI car's vehAudio (`vehicles/<vp>.json`, stock tier) in the Opponent Car group (FUN_002CFB40 from the AI
    /// setup 0x416940; another local player's car is built as the player's, `update_locals`).
    pub fn add_opponent(&mut self, vp: &str, levels: engine_sound::AudioLevels) {
        let root = self.banks.root.clone();
        let c = CarAudio::load(&mut self.banks, &root, Some(vp), true, levels);
        self.opponent_engines.push(c);
    }

    /// Drives each AI car's vehAudio as the player's (the same FUN_002D0CF8; its voices start with the car's pan).
    pub fn update_opponents(&mut self, states: &[CarSoundState], dt: f32) {
        for (o, st) in self.opponent_engines.iter_mut().zip(states) {
            PLAY_PAN.with(|c| c.set(play_pan_degrees(st.listener_pan)));
            if let Some(e) = &mut o.engine {
                e.model.hold = self.pre_race;
            }
            o.update(&self.audio, &mut self.banks, st, dt);
        }
        PLAY_PAN.with(|c| c.set(0));
    }

    /// The vehAudio reset FUN_002D0508 of racer `racer` (0 the player, k + 1 the k-th AI car with an audio object,
    /// `CarAudio::reset`), with its powerup voices (+0x48 / +0x4C vt+0x20: stopped).
    pub fn reset_racer(&mut self, racer: usize, ai_index: Option<usize>) {
        let car = match ai_index {
            Some(k) => self.opponent_engines.get_mut(k),
            None if racer == 0 => Some(&mut self.car),
            None => None,
        };
        if let Some(c) = car {
            c.reset(&self.audio);
        }
        for voice in [0, 1] {
            if let Some((_, set)) = self.powerup_voices.get_mut(&(racer, voice)) {
                set.stop(&self.audio);
            }
        }
    }

    /// Stops every AI car voice (no opponents any more).
    pub fn clear_opponents(&mut self) {
        for o in &mut self.opponent_engines {
            o.stop(&self.audio);
        }
        self.opponent_engines.clear();
    }

    /// FUN_00205A78(manager, 1, 0): the speech channel stops (the pre-race skip).
    pub fn stop_speech(&mut self) {
        self.speech.ready = None;
        self.speech.loading = None;
        if let Some(v) = self.speech.current.take() {
            self.audio.stop(v);
        }
    }

    /// A speech event from the game (FUN_001A4660 → FUN_001A4C18; `speech_event`), `heli` its last argument.
    pub fn speech_event(&mut self, id: u8, arg: u32) {
        use garage_pool::*;
        let line = match id {
            speech_event::HOOKMAN => {
                self.hookman_speech((arg & 0xFF) as i8 as i32, ((arg >> 8) & 0xFF) as i8 as i32);
                return;
            }
            speech_event::NARRATOR => {
                self.narrator_speech();
                return;
            }
            // FUN_001BA690 / FUN_001BA618: gap 1, delay 0.5.
            speech_event::UNLOCK_PERFORMANCE | speech_event::UNLOCK_PARTS => self.speech.garage_line(UNLOCK_PARTS, 1.0, 0.5),
            speech_event::UNLOCK_PAINT => self.speech.garage_line(UNLOCK_PAINT, 1.0, 0.5),
            // FUN_001BA708: gap −1, delay 2.
            speech_event::UPGRADE => self.speech.garage_line(UPGRADE, -1.0, 2.0),
            _ => {
                self.speech.event(id, arg);
                return;
            }
        };
        if line {
            self.speech_mix_start();
        }
    }

    /// FUN_001B9778's FUN_001B89B0 (career, offline, with a game state): the nine garage pools from `garage_lists`;
    /// a list that does not load adds nothing and a pool left empty is dropped (FUN_001B89B0's vt+0x1C test).
    pub fn load_garage_speech(&mut self, city: &str, tokyo: bool, class: i32) {
        let dir = self.speech.root.join("tune").join("playlist");
        self.speech.garage = garage_lists(city, tokyo, class)
            .iter()
            .map(|lists| {
                let mut pool = Playlist::parse("");
                for l in lists {
                    if let Ok(text) = mc3_assets::overlay::read_to_string(dir.join(format!("{l}.play"))) {
                        pool.songs.extend(Playlist::parse(&text).songs);
                    }
                }
                pool
            })
            .collect();
        log::info!("speech: garage pools {:?}", self.speech.garage.iter().map(|p| p.songs.len()).collect::<Vec<_>>());
    }

    /// Consume the garage line requested by FUN_001B9B34 so the caller can clear the slot's +0xD8.
    pub fn take_upgrade_line(&mut self) -> bool {
        std::mem::take(&mut self.upgrade_line_pending)
    }

    /// The career inputs of the speech update's lines (`CareerSpeech`; None outside a career session).
    pub fn set_career_speech(&mut self, c: Option<CareerSpeech>) {
        self.speech.career = c;
    }

    /// Event 0x32 (FUN_001BA780, career, offline, from FUN_003DD9B8): a local racer out suppresses only loss lines;
    /// first place (`place` 1) plays the `won` pool when it is built and the speech volume is not 0, after the
    /// `Speech` mix event (gap 1, delay 0.5); otherwise `lost_pool` picks a pool, played with gap 1 and delay 0.5
    /// without the mix event or the volume test.
    pub fn race_result_speech(&mut self, place: i32, racers: i32, out: bool, record: Option<(f32, f32)>, can_upgrade: bool) {
        // 0x1BA7DC branches on a win before the out test at 0x1BA7E4.
        if place == 1 {
            if self.speech.garage_line(garage_pool::WON, 1.0, 0.5) {
                self.speech_mix_start();
            }
            return;
        }
        if out {
            return;
        }
        if let Some(pool) = lost_pool(place, racers, record, can_upgrade, &mut self.speech.rand) {
            self.speech.play(1.0, 0.5, 400 + pool, 0);
        }
    }

    /// The other local players' car sounds (M-01), loaded on first use from each car's package (`vp`), updated as
    /// the player's (each with its own listener-relative pan).
    pub fn update_locals(&mut self, cars: &[(String, CarSoundState)], dt: f32) {
        if self.local_cars.len() != cars.len() {
            for c in &mut self.local_cars {
                c.stop(&self.audio);
            }
            let root = self.banks.root.clone();
            self.local_cars = cars.iter().map(|(vp, _)| CarAudio::load(&mut self.banks, &root, Some(vp), false, engine_sound::AudioLevels::default())).collect();
        }
        // vehAudio +0x11 for every local player's car once there are several (0x50C79C: players ≥ 2), and none of
        // the one-player parts on any car (FUN_002CFB40's session +0x50 = 1 tests).
        let several = !cars.is_empty();
        for c in std::iter::once(&mut self.car).chain(self.local_cars.iter_mut()) {
            if let Some(e) = &mut c.engine {
                e.model.no_duck = several;
            }
            if several {
                c.split_screen(&self.audio);
            }
        }
        if several {
            for o in &mut self.opponent_engines {
                o.split_screen(&self.audio);
            }
        }
        for (c, (_, st)) in self.local_cars.iter_mut().zip(cars) {
            PLAY_PAN.with(|p| p.set(play_pan_degrees(st.listener_pan)));
            c.update(&self.audio, &mut self.banks, st, dt);
        }
        PLAY_PAN.with(|p| p.set(0));
    }

    /// `car_dt` is the world step the player's car sounds run on (the vehAudio update FUN_002D0CF8 on DAT_00618E20);
    /// `dt` the frame time for the rest.
    pub fn update(&mut self, car: Option<CarSoundState>, dt: f32, car_dt: f32) {
        // The car's sounds start with its listener-relative pan; everything else plays centred.
        PLAY_PAN.with(|c| c.set(car.as_ref().map_or(0, |c| play_pan_degrees(c.listener_pan))));
        self.update_inner(car, dt, car_dt);
        PLAY_PAN.with(|c| c.set(0));
    }

    fn update_inner(&mut self, car: Option<CarSoundState>, dt: f32, car_dt: f32) {
        self.update_mix(dt);
        self.step_clock(dt);
        self.update_rest(car, dt, car_dt);
    }

    /// The SCREAM sequencer clock (240 ticks per second, SCREAM.IRX's IOP timer).
    fn step_clock(&mut self, dt: f32) {
        self.scream_accum += dt.clamp(0.0, 1.0) * scream::TICK_RATE as f32;
        let whole = self.scream_accum.floor();
        self.scream_accum -= whole;
        SCREAM_TICKS.fetch_add(whole as u64, Ordering::Relaxed);
    }

    /// The traffic's and trains' voices freed, for a load.
    pub fn stop_city(&mut self) {
        for (_, (_, _, mut set, _)) in self.traffic_voices.drain() {
            set.kill(&self.audio);
        }
        if let Some((mut set, _)) = self.traffic_siren.take() {
            set.kill(&self.audio);
        }
        for (_, (_, mut set, _)) in self.train_voices.drain() {
            set.kill(&self.audio);
        }
    }

    fn update_mix(&mut self, dt: f32) {
        // FUN_00206980: every event in state 0 / 1 advances (FUN_0020A0F8), then each group whose events report a
        // change takes the product of their factors times its base (1.0): volume clamped to 0..1 (FUN_002086E8), pitch
        // to 0..2 (FUN_00208720); a group nobody reports keeps its last values.
        for e in &mut self.mix_events {
            if e.state < 2 {
                e.update(dt);
            }
        }
        for g in 0..14 {
            let mut changed = false;
            let (mut v, mut p) = (1.0f32, 1.0f32);
            for e in &mut self.mix_events {
                if let Some((ev, ep)) = e.factors(g) {
                    changed = true;
                    v *= ev;
                    p *= ep;
                }
            }
            if changed {
                self.mix_state[g] = (v.clamp(0.0, 1.0), p.clamp(0.0, 2.0));
            }
        }
        self.audio.set_mix(self.mix_state);
    }

    fn update_rest(&mut self, car: Option<CarSoundState>, dt: f32, car_dt: f32) {
        let f = self.speech.update(&self.audio, dt);
        if f.beep && option_voice() != 0.0 {
            self.play_hud("Hud_MC3:TWO_WAY_BEEP");
        }
        // FUN_001B9B34: with no group-1 sound playing or waiting, a running `Speech` mix event (7) ramps out.
        if f.idle {
            if let Some(e) = self.mix_events.get_mut(7) {
                e.stop();
            }
        }
        if f.mix_start {
            self.speech_mix_start();
        }
        if f.upgrade_line {
            self.upgrade_line_pending = true;
            self.speech_event(speech_event::UPGRADE, 0);
        }
        if let Some(car) = &car {
            let frames = self.car.update(&self.audio, &mut self.banks, car, car_dt);
            for _ in 0..frames {
                self.ability_step(car);
            }
        }
        // The reverb requests of the frame: each player with a car (the players' update FUN_0051A100, 0x51A444:
        // level 2, the preset of its tyre object's SndFx +0x68) and each playing siren (FUN_00209C20); then the
        // manager's update sends what changed.
        let players = std::iter::once(&self.car).take(usize::from(car.is_some())).chain(self.local_cars.iter());
        for c in players {
            if let Some(t) = &c.tyres {
                self.reverb.request_preset(2.0, t.model.surface.fx);
            }
            if let Some((level, depth, kind)) = c.reverb_request {
                self.reverb.request(level, depth, kind);
            }
        }
        for c in &self.opponent_engines {
            if let Some((level, depth, kind)) = c.reverb_request {
                self.reverb.request(level, depth, kind);
            }
        }
        if let Some((level, depth, kind)) = self.traffic_siren_reverb.take() {
            self.reverb.request(level, depth, kind);
        }
        let sent = self.reverb.update();
        self.send_reverb(sent);
    }

    fn send_reverb(&self, c: crate::audio_reverb::ReverbCommands) {
        if let Some(d) = c.depth {
            self.audio.set_reverb_depth(d);
        }
        if let Some(t) = c.kind {
            self.audio.set_reverb_type(t);
        }
    }

    /// The race set-up FUN_002079F0 (the loading state FUN_001A99C0): the reverb back to no depth.
    pub fn reverb_setup(&mut self) {
        let sent = self.reverb.setup();
        self.send_reverb(sent);
    }

    /// The HUD reset FUN_00272690's sound part: the ability bar's vt+0x34 FUN_00299F80 (+0x5C = 0; its START +0x54
    /// and LOOP +0x58 stopped when playing) and the slipstream bar's FUN_0028C508 → FUN_0028C528 (the meter +0x54 and
    /// the full alert +0x58 stopped when playing; its last value is kept).
    pub fn hud_reset(&mut self) {
        let audio = &self.audio;
        if let Some((_, start, lp, _)) = &mut self.ability {
            for s in [start, lp] {
                if s.playing(audio) {
                    s.stop(audio);
                }
            }
        }
        self.ability_on = false;
        for n in ["Hud_MC3:HUD_SST_METER", "Hud_MC3:HUD_SST_FULL_ALERT"] {
            if let Some(s) = self.hud_sounds.get_mut(n)
                && s.playing(audio)
            {
                s.stop(audio);
            }
        }
    }

    /// The ability's HUD sounds, once per game frame (player 0's).
    fn ability_step(&mut self, car: &CarSoundState) {
        // The ability's HUD sounds: on entering the meter's "on" state START plays (+0x54) and LOOP starts (+0x58);
        // on leaving, LOOP stops and END plays. Bank `Hud_In_The_Zone` / `Hud_Agro` / `Hud_Roar`, sounds by
        // `tune/audio/common.txt` entries (DAT_006B50C0: Zone 63..65, Agro 0..2, Roar 35..37), with the ability's mix
        // event (FUN_00206880 / FUN_002068D8, index = the kind). FUN_0029A018 / FUN_0029A1C8 / FUN_0029A398: Agro
        // and Roar start only with the value +0xFC above 0 (Zone has no such test); all stop only on leaving the
        // active state.
        if let Some((kind, active, positive)) = car.ability {
            if self.ability.as_ref().map(|a| a.0) != Some(kind) {
                let (bank, tag) = match kind {
                    0 => ("Hud_In_The_Zone", "ZONE"),
                    1 => ("Hud_Agro", "AGRO"),
                    _ => ("Hud_Roar", "ROAR"),
                };
                // Mix group 6 `Hud And Checkpoints` (the zone meter's setup passes manager +0x28).
                let t = |s: &str, b: &mut Banks| {
                    let mut set = b.tones(&format!("{bank}:{tag}_{s}"), bank);
                    set.mix = 6;
                    set
                };
                let (start, lp, end) = (t("START", &mut self.banks), t("LOOP", &mut self.banks), t("END", &mut self.banks));
                self.ability = Some((kind, start, lp, end));
                self.ability_on = false;
            }
            if let Some((_, start, lp, end)) = &mut self.ability {
                if active && !self.ability_on && (kind == 0 || positive) {
                    // FUN_00206880(manager, index): the ability's mix event ramps in.
                    if let Some(e) = self.mix_events.get_mut(kind as usize) {
                        e.start();
                    }
                    start.stop(&self.audio);
                    start.drive(&self.audio, 1.0, 1.0, 1.0);
                    lp.drive(&self.audio, 1.0, 1.0, 1.0);
                } else if !active && self.ability_on {
                    if let Some(e) = self.mix_events.get_mut(kind as usize) {
                        e.stop();
                    }
                    lp.stop(&self.audio);
                    end.stop(&self.audio);
                    end.drive(&self.audio, 1.0, 1.0, 1.0);
                }
            }
            if active && (kind == 0 || positive) {
                self.ability_on = true;
            } else if !active {
                self.ability_on = false;
            }
        }
    }

    /// Offline check: scripted run (full throttle 0 -> 40 m/s, lift off, slide, impact) mixed to a 16-bit WAV.
    pub fn sound_check(root: &Path, car: &str, out: &Path) -> Result<()> {
        let mut game = Self::with(Audio::offline(), root, Some(car), Some("atlanta"), engine_sound::AudioLevels::default());
        game.music.enabled = false;
        let rate = 44100u32;
        let mut pcm: Vec<f32> = Vec::new();
        let dt = 1.0 / 60.0;
        let mut speed = 0.0f32;
        let mut hit = false;
        for step in 0..(10 * 60) {
            let t = step as f32 * dt;
            let (throttle, lateral) = match t {
                t if t < 6.0 => (1.0, 0.0),
                t if t < 8.0 => (0.0, 0.0),
                _ => (0.6, 9.0),
            };
            let before = speed;
            speed = if t < 6.0 { (speed + 7.0 * dt).min(40.0) } else if t < 9.5 { speed - 3.0 * dt } else { 0.0 };
            // A scripted wall hit when the car stops at 9.5 s (impulse = 1400 kg × speed lost).
            let impacts = if 9.5 <= t && !hit { hit = true; vec![(1400.0 * before, false)] } else { Vec::new() };
            game.update(Some(CarSoundState { burnout: 0.0, in_fluid: false, speed, body_speed: speed, lateral_speed: lateral, throttle, listener_distance: 6.0, listener_pan: 0.0, backfire_fired: false, boost_fired: None, ability: None, horn: false, hydraulics: None, air_ride: None, drive: None, wheels: None, impacts, siren_on: None }), dt, dt);
            pcm.extend(game.audio.render_offline(dt, rate));
        }
        let mut bytes = Vec::with_capacity(44 + pcm.len() * 2);
        let data_len = (pcm.len() * 2) as u32;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 4).to_le_bytes());
        bytes.extend_from_slice(&4u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for s in pcm {
            bytes.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
        }
        mc3_assets::fs::write(out, bytes)?;
        Ok(())
    }

    /// MUSIC_UP: the next song in list order (event 35).
    pub fn next_track(&mut self) {
        self.music.enabled = true;
        self.music.step(&self.audio, true);
    }

    /// MUSIC_DOWN: the previous song in list order (event 34).
    pub fn previous_track(&mut self) {
        self.music.enabled = true;
        self.music.step(&self.audio, false);
    }

    pub fn toggle_music(&mut self) {
        self.music.enabled = !self.music.enabled;
        if self.music.enabled {
            self.music.index = self.music.index.max(0);
            self.music.next(&self.audio);
        } else {
            self.music.stop(&self.audio, true);
        }
    }

    pub fn status(&self) -> String {
        let rpm = self.car.engine.as_ref().map(|e| format!("{:.0} rpm g{}", e.drivetrain.rpm, e.drivetrain.gear as i32 - 1)).unwrap_or_default();
        format!("{rpm}  ♪ {}", if self.music.enabled { self.music.title.as_str() } else { "off" })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_group_but_pause_is_held_by_the_pause() {
        let text: String = MIX_BLOCKS.iter().map(|b| format!("{b} {{\n MuteOnPause {} \n}}\n", u8::from(*b != "Pause"))).collect();
        let mix = mc3_assets::tune::Tune::parse(&format!("mix {{\n{text}}}\n"));
        assert_eq!(mute_on_pause(Some(&mix)), 0x3FFF & !(1 << 10));
        assert_eq!(mute_on_pause(None), 0);
    }

    #[test]
    fn garage_upgrade_line_is_reported_once_after_four_changes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/no-audio-assets");
        let mut a = GameAudio::with(Audio::offline(), &root, None, None, engine_sound::AudioLevels::default());
        let mut c = CareerSpeech { left_state: 3, changed_bits: 0x7, ..Default::default() };
        a.set_career_speech(Some(c));
        a.update(None, 1.0 / 30.0, 1.0 / 30.0);
        assert!(!a.take_upgrade_line());
        c.changed_bits |= 0x8000_0000;
        a.set_career_speech(Some(c));
        a.update(None, 1.0 / 30.0, 1.0 / 30.0);
        assert!(a.take_upgrade_line());
        assert!(!a.take_upgrade_line());
        a.update(None, 1.0 / 30.0, 1.0 / 30.0);
        assert!(!a.take_upgrade_line());
    }

    /// Leaving a race: the list is gone at once, the song 0.5 s later.
    #[test]
    fn the_music_fades_when_a_race_is_left() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio");
        if !root.join("tune/playlist/city/atlanta/music/frontend.play").on_disk() {
            return;
        }
        let mut a = GameAudio::with(Audio::offline(), &root, None, Some("atlanta"), engine_sound::AudioLevels::default());
        a.music_race_start();
        a.update_streams(None, None, 0.02);
        assert!(a.music.slot.busy(MUSIC));
        a.music_fade_out();
        assert_eq!(a.music_list_len(), 0);
        for _ in 0..4 {
            a.music_fade_step(0.1);
        }
        assert!(0.0 < a.music.fade && a.music.slot.busy(MUSIC));
        a.music_fade_step(0.11);
        assert!(!a.music.slot.busy(MUSIC));
    }

    /// The front-end, garage and race-editor lists (music events 2, 0, 6) load from the city's folder, and leaving
    /// (events 3 / 1) empties the current list until the race's reset brings the channel's race list back.
    #[test]
    fn front_end_and_garage_lists() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio");
        if !root.join("tune/playlist/city/atlanta/music/frontend.play").on_disk() {
            return;
        }
        let mut a = GameAudio::with(Audio::offline(), &root, None, Some("atlanta"), engine_sound::AudioLevels::default());
        a.music_front_end();
        assert_eq!(a.music_list_len(), 1);
        a.music_leave_list();
        assert_eq!(a.music_list_len(), 0);
        a.music_garage();
        assert_eq!(a.music_list_len(), 7);
        a.music_race_editor();
        assert_eq!(a.music_list_len(), 113);
        a.music_leave_list();
        a.music_race_start();
        assert!(10 < a.music_list_len());
        // The update picks a song, which keeps the slot busy; stepped past the list's start the music is off, and a
        // step back on takes its first song.
        a.update_streams(None, None, 0.02);
        assert!(a.music.slot.busy(MUSIC) && a.music.on);
        let first = a.music.index;
        a.update_streams(None, None, 0.02);
        assert_eq!(a.music.index, first);
        a.music.index = 0;
        a.previous_track();
        a.update_streams(None, None, 0.5);
        assert!(!a.music.slot.busy(MUSIC) && !a.music.on && a.music.gate().walla);
        // With the music off the walla takes the voice, and gives it back.
        let (mut walla, _) = crate::walla::CityWalla::load(&root.join("tune"), "sd", crate::walla::CITY_BOUNDS[0], false, false, true, &mut GameRand::new(1));
        assert!(walla.lists.iter().all(|l| l.is_some()));
        for _ in 0..200 {
            a.update_streams(Some(&mut walla), None, 0.02);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // An option change reaches the groups at once.
        a.options = Some([0.0; 4]);
        a.impacts_volume = 0.0;
        a.update_streams(Some(&mut walla), None, 0.02);
        assert_eq!(a.impacts_volume, a.groups.impacts * option_sfx());
        assert!(a.music.slot.busy(WALLA) && a.music.slot.playing(WALLA, &a.music.voice.with(&a.audio)));
        a.next_track();
        a.update_streams(Some(&mut walla), None, 0.02);
        assert!(a.music.slot.busy(MUSIC) && a.music.index == 0 && a.music.hold > 9.0);
    }

    /// The front end's `Frontend` mix event (slot 5) takes group 8 (traffic) down to 0.009 by 0.2 s and back up
    /// after the leave; the garage's event (slot 6) waits while the front end's sounds are loaded.
    #[test]
    fn front_end_mix_event() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio");
        if !root.join("tune/mix/frontend.audeventdata").on_disk() {
            return;
        }
        let mut a = GameAudio::with(Audio::offline(), &root, None, Some("atlanta"), engine_sound::AudioLevels::default());
        a.front_end_sounds();
        for _ in 0..30 {
            a.update_mix(1.0 / 60.0);
        }
        assert!((a.mix_factors(8).0 - 0.009).abs() < 1e-3, "{:?}", a.mix_factors(8));
        a.garage_sounds(true);
        assert!(!a.garage_bank);
        a.front_end_sounds_off();
        for _ in 0..120 {
            a.update_mix(1.0 / 60.0);
        }
        assert!(0.9 < a.mix_factors(8).0, "{:?}", a.mix_factors(8));
    }

    /// The garage's entry and leave: a song of the `garage` list starts and the `Garage` mix event runs, and both end.
    #[test]
    fn garage_music_and_mix_event() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio");
        if !root.join("tune/playlist/city/atlanta/music/garage.play").on_disk() {
            return;
        }
        let mut a = GameAudio::with(Audio::offline(), &root, None, Some("atlanta"), engine_sound::AudioLevels::default());
        a.garage_sounds(true);
        a.music_garage();
        for _ in 0..30 {
            a.update_music(None, None, 1.0 / 60.0);
        }
        assert!(a.garage_bank && a.mix_events[6].state <= 1);
        assert_eq!(a.music.playlist.songs.len(), 7);
        assert!(a.music.slot.busy(MUSIC) && a.music.playlist.songs[a.music.index as usize].contains("Instrumental"));
        a.music_leave_list();
        a.garage_sounds(false);
        for _ in 0..240 {
            a.update_music(None, None, 1.0 / 60.0);
        }
        assert!(!a.garage_bank && a.mix_events[6].state > 1);
        assert!(a.music.playlist.songs.is_empty());
    }

    /// The trains' sounds (`TRAIN`, `TRAIN_HORN`) resolve in each train city's `Ambient_<letter>` bank and in
    /// `Ambient_L`, as FUN_00213900 names them.
    #[test]
    fn garage_lists_follow_fun_001b89b0() {
        let l = garage_lists("sd", false, 4);
        assert_eq!(
            l[0],
            ["city/sd/mechanic/upgrade_gen", "narrator/upgrade_gen", "narrator/upgrade_muscle", "city/sd/mechanic/upgrade_muscle", "narrator/upgrade_car", "city/sd/mechanic/upgrade_car"]
        );
        assert_eq!(l[4], ["city/sd/mechanic/lose_gen_canupgrade", "city/sd/mechanic/lose_gen_stock", "city/sd/mechanic/lose_car", "city/sd/mechanic/lose_car_canupgrade"]);
        assert_eq!(l[5], ["city/sd/mechanic/win_gen", "narrator/win_gen", "narrator/win_muscle", "city/sd/mechanic/win_car"]);
        // A sport bike in Tokyo: no narrator lists, the bike's upgrade list, no car lists.
        let t = garage_lists("tokyo", true, 6);
        assert_eq!(t[0], ["city/tokyo/mechanic/upgrade_gen", "city/tokyo/mechanic/upgrade_sportbike", "city/tokyo/mechanic/upgrade_bike"]);
        assert_eq!(t[1], ["city/tokyo/mechanic/cruise_gen_canupgrade"]);
        assert_eq!(t[5], ["city/tokyo/mechanic/win_gen"]);
        assert_eq!(t[8], ["city/tokyo/mechanic/unlock_parts"]);
    }

    #[test]
    fn lost_lines_follow_fun_001ba780() {
        use garage_pool::*;
        // No race record: always `lost, positive`, no draw.
        let mut r = GameRand::new(1);
        assert_eq!(lost_pool(3, 8, None, true, &mut r), Some(LOST_POSITIVE));
        assert_eq!(r.next(), GameRand::new(1).next());
        // Retries not above the target: the draws against 0.75 / 0.25, `lost, negative` only in last place.
        let draws = |seed: u32, n: usize| {
            let mut g = GameRand::new(seed);
            (0..n).map(|_| g.next() as f32 * 3.051_757_8e-5).collect::<Vec<_>>()
        };
        for seed in 0..64 {
            let d = draws(seed, 2);
            let want = if 0.75 < d[0] { Some(LOST_POSITIVE) } else if d[1] <= 0.25 { None } else { Some(LOST_NEGATIVE) };
            assert_eq!(lost_pool(8, 8, Some((1.0, 2.0)), false, &mut GameRand::new(seed)), want);
            let mid = if 0.75 < d[0] { Some(LOST_POSITIVE) } else { None };
            assert_eq!(lost_pool(4, 8, Some((1.0, 2.0)), false, &mut GameRand::new(seed)), mid);
        }
        // Retries above the target (f = 1 / 0.5 = 2): a car that can upgrade checks its own draw first.
        for seed in 0..64 {
            let d: Vec<f32> = draws(seed, 4).iter().map(|x| x * 2.0).collect();
            let want = if 0.5 < d[0] {
                Some(LOST_CAN_UPGRADE)
            } else if 0.5 < d[1] {
                Some(LOST_NEGATIVE)
            } else if 0.75 < d[2] {
                Some(LOST_POSITIVE)
            } else {
                (0.5 < d[3]).then_some(LOST_NEGATIVE)
            };
            assert_eq!(lost_pool(2, 8, Some((2.5, 2.0)), true, &mut GameRand::new(seed)), want);
        }
        assert_eq!((upgrade_cap(false, false), upgrade_cap(true, false), upgrade_cap(true, true), upgrade_cap(false, true)), (0, 45, 94, 94));
    }

    #[test]
    fn garage_pools_load_from_the_playlists() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio");
        let dir = root.join("tune").join("playlist");
        if !dir.join("city").join("atlanta").join("mechanic").dir_on_disk() {
            return;
        }
        for (city, tokyo) in [("atlanta", false), ("sd", false), ("detroit", false), ("tokyo", true)] {
            let lists = garage_lists(city, tokyo, 0);
            let lines = |i: usize| lists[i].iter().filter_map(|l| mc3_assets::overlay::read_to_string(dir.join(format!("{l}.play"))).ok()).map(|t| Playlist::parse(&t).songs.len()).sum::<usize>();
            // Tokyo's `unlock_paint.play` and `unlock_parts.play` ship with `num_songs: 0`, so those pools are dropped there.
            for i in [0, 1, 2, 3, 4, 5, 7, 8].into_iter().filter(|&i| !(tokyo && 7 <= i)) {
                assert!(lines(i) > 0, "{city} pool {i}");
            }
        }
    }

    #[test]
    fn train_voice_names_resolve() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let root = base.join("engine").join("audio");
        if !root.join("banks").join("ambient_d.mc3bank").on_disk() {
            return;
        }
        let mut banks = Banks::new(&root);
        let mut n = 0;
        for city in ["detroit", "sd", "tokyo"] {
            let Ok(defs) = mc3_assets::train::load_trains(base.join("assets").join("tune").join("city").join(format!("{city}.train"))) else { continue };
            for s in defs.iter().flat_map(|d| &d.segments) {
                for name in [&s.audio, &s.horn_audio].into_iter().flatten() {
                    for bank in [format!("Ambient_{}", &city[..1]), "Ambient_L".to_owned()] {
                        let set = banks.tones(&format!("{bank}:{name}"), "");
                        assert!(!set.tones.is_empty() || set.seq.is_some(), "{city}: {bank}:{name}");
                        n += 1;
                    }
                }
            }
        }
        assert!(30 < n, "{n}");
    }

    /// Every packed pool's traffic voice names resolve in its city's `Ambient_<letter>` bank and in `Ambient_L` (the
    /// split-screen bank), the skid in its own bank (traffic.md "Traffic sounds").
    #[test]
    fn traffic_voice_names_resolve() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let root = base.join("engine").join("audio");
        if !root.join("banks").join("ambient_a.mc3bank").on_disk() {
            return;
        }
        let mut banks = Banks::new(&root);
        let mut n = 0;
        for city in ["atlanta", "detroit", "sd", "tokyo"] {
            let Ok(pck) = mc3_assets::overlay::read(base.join("assets").join("resources").join("city").join(format!("{city}_traffic.pck"))) else { continue };
            for p in mc3_assets::traffic::packed_pools(&pck).unwrap() {
                let s = &p.sounds;
                for bank in [format!("Ambient_{}", &city[..1]), "Ambient_L".to_owned()] {
                    for name in [&s.drive.name, &s.whoosh.name, &s.music.name, &s.squeal.name, &s.horn].into_iter().filter(|n| !n.is_empty()) {
                        let set = banks.tones(&format!("{bank}:{name}"), "");
                        assert!(!set.tones.is_empty() || set.seq.is_some(), "{city} {}: {bank}:{name}", p.name);
                        n += 1;
                    }
                }
                for t in s.impact.iter().flat_map(|i| &i.tiers).filter(|t| !t.name.is_empty()) {
                    let set = banks.tones(&t.name, "Impacts_1");
                    assert!(!set.tones.is_empty() || set.seq.is_some(), "{}: impact {}", p.name, t.name);
                }
                if !s.skid.is_empty() {
                    let set = banks.tones(&s.skid, "");
                    assert!(!set.tones.is_empty() || set.seq.is_some(), "{}: {}", p.name, s.skid);
                }
            }
        }
        assert!(100 < n, "{n}");
    }
    #[test]
    fn cop_speech_gaps() {
        let one = |line: &str| Playlist::parse(&format!("num_songs: 1
{line}
"));
        let mut sp = Speech::new(std::path::Path::new("nowhere"), None);
        sp.pools = (0..18).map(|_| one("speech/cops/x")).collect();
        sp.prerace = [one("a"), one("b"), one("c")];
        sp.hookmen = vec![(0, 1, one("speech/narrator/h"))];
        sp.peds = [one("speech/Male_001"), Playlist::parse(""), one("speech/Female_001"), Playlist::parse("")];
        // A hookman pool (FUN_001BA4D0's gap 1.0): refused before 1 s of silence, played after.
        assert!(!sp.play(1.0, 0.0, 200, 0) && !sp.busy);
        sp.timers = [1.5; 2];
        assert!(sp.play(1.0, 0.0, 200, 0) && sp.busy);
        assert!(!sp.play(1.0, 0.0, 201, 0), "no such pool");
        sp.busy = false;
        sp.loading = None;
        sp.timers = [0.0; 2];
        // Silence shorter than the 4 s gap: the warning is refused, the backup call kept for later.
        sp.event(speech_event::WARNING, 0);
        assert!(!sp.busy);
        sp.event(speech_event::REQUEST_BACKUP, 0);
        assert_eq!(sp.backup, Some(false));
        // After 9 s of silence the warning plays, the manager turns busy and the timer restarts.
        sp.backup = None;
        sp.timers = [9.0; 2];
        sp.event(speech_event::WARNING, 0);
        assert!(sp.busy && sp.timers[0] == 0.0);
        // While busy nothing else starts; 0x28 only sets the responding flag.
        sp.event(speech_event::DETAIN, 0);
        sp.event(speech_event::RESPONDING, 1);
        assert!(sp.responding && sp.loading.is_some());
        // The pre-race chatter has gap −1: it plays at once when nothing else does.
        sp.busy = false;
        sp.timers = [0.0; 2];
        sp.event(speech_event::PRERACE, 2);
        assert!(sp.busy);
        // A pedestrian's dive (event 0x24): channel 1's gap 2.0, only at 10..125 mph, and above 85 mph the empty
        // `_quick` pools.
        let reset = |sp: &mut Speech| {
            sp.busy = false;
            sp.loading = None;
            sp.timers = [0.0, 3.0];
        };
        reset(&mut sp);
        assert!(!sp.ped(false, 5.0 * 0.44704) && !sp.ped(true, 130.0 * 0.44704) && !sp.ped(false, 90.0 * 0.44704));
        assert!(sp.ped(true, 40.0 * 0.44704) && sp.timers == [0.0, 0.0]);
        reset(&mut sp);
        sp.timers[1] = 2.0;
        assert!(!sp.ped(false, 40.0 * 0.44704), "the gap must be passed");
    }


    #[test]
    fn song_title_ids_follow_fun_001ada78() {
        assert_eq!(title_id(Some("music\\Techno\\AztecMystic_Aguila")), "music_Techno_AztecMystic_Aguila");
        assert_eq!(title_id(Some("music\\Drum_N_Bass\\Aquasky_Spectre")), "music_Drum_N_Bass_Aquasky_Spectre");
        // Forward slashes: the first becomes `_`, the text is cut at the second.
        assert_eq!(title_id(Some("music/Techno/AztecMystic_Aguila")), "music_Techno");
        assert_eq!(title_id(None), "music_Off");
    }

    #[test]
    fn music_channels_name_their_lists() {
        assert_eq!(channel_lists(5), ["sd".to_string(), "sd_raceover_music".into(), "sd_raceover_lose_music".into()]);
        assert_eq!(channel_lists(3)[0], "drums_bass_race_music");
        assert_eq!(channel_lists(4)[2], "dance_hall_raceover_lose_music");
    }

    #[test]
    fn music_steps_in_list_order() {
        assert_eq!(step_index(0, 3, true), 1);
        assert_eq!(step_index(2, 3, true), -1);
        assert_eq!(step_index(-1, 3, true), 0);
        assert_eq!(step_index(1, 3, false), 0);
        assert_eq!(step_index(0, 3, false), -1);
        assert_eq!(step_index(-1, 3, false), 2);
    }


    #[test]
    fn listener_pan_folds_behind() {
        use glam::Vec3;
        let (l, right) = (Vec3::ZERO, Vec3::X);
        assert!(listener_pan(l, l, right, Vec3::new(0.0, 0.0, -10.0)).abs() < 1e-6, "ahead");
        assert!((listener_pan(l, l, right, Vec3::new(10.0, 0.0, 0.0)) - 1.0).abs() < 1e-6, "right");
        assert!((listener_pan(l, l, right, Vec3::new(0.0, 0.0, 10.0)) - 2.0).abs() < 1e-6, "behind");
        assert!((listener_pan(l, l, right, Vec3::new(-10.0, 0.0, 0.1)) - 3.0).abs() < 1e-2, "left, just behind");
        assert_eq!(play_pan_degrees(1.0), 90);
        assert_eq!(play_pan_degrees(-0.5), 315);
        assert_eq!(play_pan_degrees(2.0), 180);
    }

    #[test]
    fn playlist_picks_like_the_game() {
        let mut p = Playlist::parse("num_songs: 3\r\nmusic\\A\\x # comment\r\n  music\\B\\y\r\n\r\nmusic\\C\\z\r\n");
        assert_eq!(p.songs, vec!["music\\A\\x", "music\\B\\y", "music\\C\\z"]);
        let mut r = GameRand::new(1);
        let mut seen: Vec<usize> = (0..3).map(|_| p.pick(&mut r).unwrap()).collect();
        seen.sort();
        assert_eq!(seen, vec![0, 1, 2], "a bag under 32 songs plays each once");
        let mut two = Playlist::parse("num_songs: 2\nA\nB\n");
        assert_eq!((two.pick(&mut r), two.pick(&mut r)), (Some(1), Some(0)));
    }

    #[test]
    fn game_rand_matches_the_msvc_style_lcg() {
        let mut r = GameRand::new(1);
        assert_eq!([r.next(), r.next(), r.next()], [41, 18467, 6334]);
    }

    use super::*;

    #[test]
    fn a_prop_voice_fades_from_near_to_far() {
        // The planter's record: near 10, far 40, exponent 2.
        assert_eq!(positional_gain(5.0, 10.0, 40.0, 2.0), 1.0);
        assert!((positional_gain(25.0, 10.0, 40.0, 2.0) - 0.25).abs() < 1e-6);
        assert_eq!(positional_gain(40.0, 10.0, 40.0, 2.0), 0.0);
        assert_eq!(positional_gain(f32::INFINITY, 10.0, 40.0, 2.0), 0.0);
    }

    #[test]
    fn vp_names() {
        assert_eq!(vp_name("../out/engine/vp_350z_04.glb"), "vp_350z_04");
        assert_eq!(vp_name("vp_d_cobalt_05"), "vp_d_cobalt_05");
    }
}

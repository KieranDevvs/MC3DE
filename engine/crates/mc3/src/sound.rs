//! Game audio: the car engine sound (traced model in `engine_sound.rs`), tyre skids, impacts and music streams.
//! Assets come from `mc3de audio` (default folder: `<scene dir>/audio`).
//!
//! The engine-sound mixing is ported from the game. Its inputs (engine RPM, gear, load) come from an interim
//! automatic gearbox until the game's drivetrain is ported (checklist GU-03). The skid, impact and music
//! choices are still interim (GU-04, GU-05).

use crate::engine_sound::{self, DriveState, EngineVoiceSet, VehicleAudio, VehicleEngineSound};
use anyhow::{Context, Result};
use mc3_audio::{Audio, Bank, BankSound, Group, Sound, VoiceId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

/// "Player Car" mixer group volume (tune/audio/volumegroup.mix, FUN_00205ee0 slot +0x18).
const PLAYER_CAR_GROUP_VOLUME: f32 = 0.87;

/// A bank plus its `.td` name table.
struct NamedBank {
    bank: Bank,
    names: HashMap<String, usize>,
}

impl NamedBank {
    fn load(root: &Path, name: &str) -> Result<NamedBank> {
        let lower = name.to_lowercase();
        let td = std::fs::read_to_string(root.join("engines").join(format!("{lower}.td"))).with_context(|| format!("{lower}.td"))?;
        let bank = Bank::load(root.join("banks").join(format!("{lower}.mc3bank")))?;
        // TD_FILE 3.0 / NUMSOUNDS n / then per sound: NAME, sound index, flag (FUN_004481c0)
        let tokens: Vec<&str> = td.split_whitespace().collect();
        let start = tokens.iter().position(|t| *t == "NUMSOUNDS").map(|i| i + 2).unwrap_or(tokens.len());
        let mut names = HashMap::new();
        for chunk in tokens[start..].chunks(3) {
            if let [label, index, _] = chunk {
                if let Ok(i) = index.parse::<usize>() {
                    names.insert(label.to_uppercase(), i);
                }
            }
        }
        Ok(NamedBank { bank, names })
    }
}

/// One playing tone of a sample: the mixer voice and its SCREAM sound/tone volume and pan.
struct ToneVoice {
    sound: Sound,
    scale: f32,
    pan: f32,
    voice: Option<VoiceId>,
}

/// Mixer voices for one engine-audio object (Engine or Exhaust): per sample, the tones of its bank sound.
struct SetVoices {
    samples: Vec<Vec<ToneVoice>>,
}

impl SetVoices {
    fn new(set: &EngineVoiceSet, banks: &mut HashMap<String, NamedBank>, root: &Path) -> SetVoices {
        let mut samples = Vec::new();
        for s in &set.data.samples {
            let (bank_name, sound_name) = s.name.split_once(':').unwrap_or((set.data.bank.as_str(), s.name.as_str()));
            let key = bank_name.to_lowercase();
            if !banks.contains_key(&key) {
                match NamedBank::load(root, bank_name) {
                    Ok(b) => {
                        banks.insert(key.clone(), b);
                    }
                    Err(e) => log::warn!("engine bank {bank_name}: {e:#}"),
                }
            }
            let tones = banks
                .get(&key)
                .and_then(|b| b.names.get(&sound_name.to_uppercase()).and_then(|&i| b.bank.sounds.get(i)).map(|snd: &BankSound| (b, snd)))
                .map(|(b, snd)| {
                    snd.tones
                        .iter()
                        .filter_map(|t| {
                            let sound = b.bank.samples.get(t.sample)?.clone();
                            // Sound and tone volumes are 0-127; pan is in degrees (0 centre, 90 right).
                            // Interim: how SCREAM combines these is not traced yet (GU-02).
                            let scale = snd.volume as f32 / 127.0 * t.volume as f32 / 127.0;
                            let pan = (t.pan as f32).to_radians().sin();
                            Some(ToneVoice { sound, scale, pan, voice: None })
                        })
                        .collect()
                })
                .unwrap_or_else(|| {
                    log::warn!("engine sound {}: not in its bank", s.name);
                    Vec::new()
                });
            samples.push(tones);
        }
        SetVoices { samples }
    }

    /// FUN_0056ed58 + voice update: start/stop at the 0.005 threshold, then volume (√ of the linear
    /// volume, as the IOP receives (√v − 1)·5000 and rescales it linearly) and pitch (× Doppler).
    fn apply(&mut self, audio: &Audio, set: &EngineVoiceSet, gain: f32, doppler: f32) {
        for (tones, mix) in self.samples.iter_mut().zip(&set.mix) {
            for t in tones.iter_mut() {
                if 0.005 < mix.volume {
                    let amp = (mix.volume.clamp(0.0, 1.0) * gain).max(0.0).sqrt() * t.scale;
                    let pitch = mix.pitch * doppler;
                    match t.voice {
                        Some(v) if audio.set(v, amp, pitch, t.pan) => {}
                        _ => t.voice = Some(audio.play(&t.sound, Group::Effects, amp, pitch, t.pan)),
                    }
                } else if let Some(v) = t.voice.take() {
                    audio.stop(v);
                }
            }
        }
    }
}

/// Interim drivetrain for the sound inputs until the game's vehCarSim is ported (GU-03): the 350Z's engine
/// RPMs from its pack, and an automatic gearbox with placeholder ratios.
struct InterimDrivetrain {
    gear: usize,
    rpm: f32,
}

const GEARS: [f32; 6] = [3.6, 2.2, 1.55, 1.2, 1.0, 0.82];
const FINAL_DRIVE: f32 = 3.7;
const WHEEL_RADIUS: f32 = 0.33;
const IDLE_RPM: f32 = 1000.0;
const OPT_RPM: f32 = 6000.0;
const MAX_RPM: f32 = 6800.0;

impl InterimDrivetrain {
    fn update(&mut self, speed: f32, throttle: f32, dt: f32) -> DriveState {
        let wheel_rpm = speed.abs() / WHEEL_RADIUS * 60.0 / std::f32::consts::TAU;
        let mut target = wheel_rpm * GEARS[self.gear] * FINAL_DRIVE;
        if target > OPT_RPM && self.gear + 1 < GEARS.len() {
            self.gear += 1;
            target = wheel_rpm * GEARS[self.gear] * FINAL_DRIVE;
        } else if target < 2600.0 && self.gear > 0 {
            self.gear -= 1;
            target = wheel_rpm * GEARS[self.gear] * FINAL_DRIVE;
        }
        if speed.abs() < 6.0 {
            target = target.max(IDLE_RPM + throttle * 3000.0);
        }
        let target = target.clamp(IDLE_RPM, MAX_RPM);
        self.rpm += (target - self.rpm) * (1.0 - (-dt * 8.0).exp());
        DriveState {
            rpm: self.rpm,
            idle_rpm: IDLE_RPM,
            opt_rpm: OPT_RPM,
            max_rpm: MAX_RPM,
            load: throttle,
            throttle,
            gear: self.gear as i32 + 2,
            gear_count: GEARS.len() as i32 + 2,
            wheelie: false,
            warble_allowed: true,
            sim_b0: 1.0,
            rev_gate: 0.0,
        }
    }
}

pub struct EngineSound {
    model: VehicleEngineSound,
    engine_voices: SetVoices,
    exhaust_voices: SetVoices,
    drivetrain: InterimDrivetrain,
    previous_distance: Option<f32>,
}

impl EngineSound {
    /// Loads `vehicles/<vp>.json` (the car's vehAudio record) and the banks its samples name.
    fn load(root: &Path, vp: &str, upgrade: usize) -> Result<EngineSound> {
        let path = root.join("vehicles").join(format!("{vp}.json"));
        let json = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let audio: VehicleAudio = serde_json::from_str(&json).with_context(|| format!("parsing {}", path.display()))?;
        anyhow::ensure!(!audio.levels.is_empty(), "{vp}: no vehAudio levels");
        let model = VehicleEngineSound::new(audio, upgrade);
        let mut banks = HashMap::new();
        let engine_voices = SetVoices::new(&model.engine, &mut banks, root);
        let exhaust_voices = SetVoices::new(&model.exhaust, &mut banks, root);
        log::info!("engine sound {vp}: engine {} / exhaust {} samples", model.engine.data.samples.len(), model.exhaust.data.samples.len());
        Ok(EngineSound { model, engine_voices, exhaust_voices, drivetrain: InterimDrivetrain { gear: 0, rpm: IDLE_RPM }, previous_distance: None })
    }

    /// `distance`: listener (camera) to car, for attenuation and Doppler.
    fn update(&mut self, audio: &Audio, speed: f32, throttle: f32, distance: f32, dt: f32) {
        let drive = self.drivetrain.update(speed, throttle, dt);
        self.model.update(&drive, dt);
        let doppler = engine_sound::doppler(distance, self.previous_distance.unwrap_or(distance));
        self.previous_distance = Some(distance);
        let att = |set: &EngineVoiceSet| engine_sound::attenuation(distance, set.data.near_dist, set.data.far_dist);
        let (ea, xa) = (att(&self.model.engine), att(&self.model.exhaust));
        self.engine_voices.apply(audio, &self.model.engine, ea * PLAYER_CAR_GROUP_VOLUME, doppler);
        self.exhaust_voices.apply(audio, &self.model.exhaust, xa * PLAYER_CAR_GROUP_VOLUME, doppler);
    }
}
/// Background-loaded music: random tracks from `streams/music/**.rstm`.
struct Music {
    tracks: Vec<PathBuf>,
    current: Option<VoiceId>,
    loading: Option<Receiver<Result<Sound>>>,
    enabled: bool,
    pub title: String,
}

impl Music {
    fn new(root: &Path) -> Music {
        let mut tracks = Vec::new();
        let mut stack = vec![root.join("streams").join("music")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let p = entry.path();
                if p.is_dir() {
                    // Transitions are short stingers, not songs.
                    if !p.ends_with("Transitions") {
                        stack.push(p);
                    }
                } else if p.extension().is_some_and(|e| e == "rstm") {
                    tracks.push(p);
                }
            }
        }
        log::info!("music: {} tracks", tracks.len());
        Music { tracks, current: None, loading: None, enabled: true, title: String::new() }
    }

    fn next(&mut self, audio: &Audio) {
        if let Some(v) = self.current.take() {
            audio.stop(v);
        }
        if self.tracks.is_empty() || !self.enabled {
            return;
        }
        let path = self.tracks[rand::random_range(0..self.tracks.len())].clone();
        self.title = path.file_stem().map(|s| s.to_string_lossy().replace('_', " - ")).unwrap_or_default();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(mc3_audio::load_rstm(&path));
        });
        self.loading = Some(rx);
    }

    fn update(&mut self, audio: &Audio) {
        if let Some(rx) = &self.loading {
            if let Ok(result) = rx.try_recv() {
                self.loading = None;
                match result {
                    Ok(sound) => {
                        log::info!("music: {} ({:.0} s)", self.title, sound.duration());
                        self.current = Some(audio.play(&sound, Group::Music, 1.0, 1.0, 0.0));
                    }
                    Err(e) => log::warn!("music: {e:#}"),
                }
            }
        } else if self.enabled && self.current.is_none_or(|v| !audio.is_playing(v)) {
            self.next(audio);
        }
    }
}

pub struct GameAudio {
    audio: Audio,
    engine: Option<EngineSound>,
    skid: Option<VoiceId>,
    impacts: Vec<Sound>,
    music: Music,
    last_speed: f32,
    impact_cooldown: f32,
}

/// Per-frame car state the sounds follow.
#[derive(Clone, Copy, Debug, Default)]
pub struct CarSoundState {
    pub speed: f32,
    pub lateral_speed: f32,
    pub throttle: f32,
    /// Distance from the listener (camera) to the car, in metres.
    pub listener_distance: f32,
}

/// The car package name for a car argument: "../out/engine/vp_350z_04.glb" -> "vp_350z_04".
pub fn vp_name(car: &str) -> String {
    Path::new(car).file_stem().and_then(|s| s.to_str()).unwrap_or(car).to_lowercase()
}

impl GameAudio {
    pub fn new(root: &Path, car: Option<&str>) -> GameAudio {
        Self::with(Audio::new(), root, car)
    }

    pub fn with(audio: Audio, root: &Path, car: Option<&str>) -> GameAudio {
        let engine = car.and_then(|c| {
            let vp = vp_name(c);
            EngineSound::load(root, &vp, 0).map_err(|e| log::warn!("no engine sound: {e:#}")).ok()
        });
        let skid = Bank::load(root.join("banks").join("tireskidsv3.mc3bank"))
            .ok()
            .and_then(|b| b.samples.into_iter().find(|s| s.loop_start.is_some()))
            .filter(|_| car.is_some())
            .map(|s| audio.play(&s, Group::Effects, 0.0, 1.0, 0.0));
        let impacts = Bank::load(root.join("banks").join("impacts_1.mc3bank")).map(|b| b.samples.into_iter().take(24).collect()).unwrap_or_default();
        let music = Music::new(root);
        GameAudio { audio, engine, skid, impacts, music, last_speed: 0.0, impact_cooldown: 0.0 }
    }

    pub fn update(&mut self, car: Option<CarSoundState>, dt: f32) {
        self.music.update(&self.audio);
        self.impact_cooldown -= dt;
        let Some(car) = car else { return };
        if let Some(engine) = &mut self.engine {
            engine.update(&self.audio, car.speed, car.throttle, car.listener_distance, dt);
        }
        if let Some(skid) = self.skid {
            let slip = ((car.lateral_speed.abs() - 2.0) / 8.0).clamp(0.0, 1.0);
            self.audio.set(skid, slip * 0.8, 0.9 + slip * 0.2, 0.0);
        }
        // Impact: a sudden loss of speed.
        let drop = self.last_speed.abs() - car.speed.abs();
        if drop > 2.5 && self.impact_cooldown <= 0.0 && !self.impacts.is_empty() {
            let s = &self.impacts[rand::random_range(0..self.impacts.len())];
            self.audio.play(s, Group::Effects, (drop / 10.0).clamp(0.3, 1.0), 1.0, 0.0);
            self.impact_cooldown = 0.3;
        }
        self.last_speed = car.speed;
    }

    /// Offline check: scripted run (full throttle 0 -> 40 m/s, lift off, slide, impact) mixed to a 16-bit WAV.
    pub fn sound_check(root: &Path, car: &str, out: &Path) -> Result<()> {
        let mut game = Self::with(Audio::offline(), root, Some(car));
        game.music.enabled = false;
        let rate = 44100u32;
        let mut pcm: Vec<f32> = Vec::new();
        let dt = 1.0 / 60.0;
        let mut speed = 0.0f32;
        for step in 0..(10 * 60) {
            let t = step as f32 * dt;
            let (throttle, lateral) = match t {
                t if t < 6.0 => (1.0, 0.0),
                t if t < 8.0 => (0.0, 0.0),
                _ => (0.6, 9.0),
            };
            speed = if t < 6.0 { (speed + 7.0 * dt).min(40.0) } else if t < 9.5 { speed - 3.0 * dt } else { 0.0 };
            game.update(Some(CarSoundState { speed, lateral_speed: lateral, throttle, listener_distance: 6.0 }), dt);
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
        std::fs::write(out, bytes)?;
        Ok(())
    }

    pub fn next_track(&mut self) {
        self.music.enabled = true;
        self.music.next(&self.audio);
    }

    pub fn toggle_music(&mut self) {
        self.music.enabled = !self.music.enabled;
        if self.music.enabled {
            self.music.next(&self.audio);
        } else if let Some(v) = self.music.current.take() {
            self.audio.stop(v);
        }
    }

    pub fn status(&self) -> String {
        let rpm = self.engine.as_ref().map(|e| format!("{:.0} rpm g{}", e.drivetrain.rpm, e.drivetrain.gear + 1)).unwrap_or_default();
        format!("{rpm}  ♪ {}", if self.music.enabled { self.music.title.as_str() } else { "off" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vp_names() {
        assert_eq!(vp_name("../out/engine/vp_350z_04.glb"), "vp_350z_04");
        assert_eq!(vp_name("vp_d_cobalt_05"), "vp_d_cobalt_05");
    }
}

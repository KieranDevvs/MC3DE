//! Game audio: car engine (the car's `.td` layer table + engine bank), tyre skids, impacts, gear shifts and music
//! streams. Assets come from `mc3de audio` (default folder: `<scene dir>/audio`).
//!
//! The engine RPM comes from a simple automatic gearbox until the game's drivetrain is ported (checklist X-08,
//! V-02); layer reference RPMs and on/off-load mixing are approximations (A-04).

use anyhow::{Context, Result};
use mc3_audio::{Audio, Bank, Group, Sound, VoiceId};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

/// One engine layer from the `.td` table: `<NAME>_ENGINE` (on load) or `<NAME>_TAIL` (exhaust / off load).
struct Layer {
    voice: VoiceId,
    reference_rpm: f32,
    tail: bool,
}

const GEARS: [f32; 6] = [3.6, 2.2, 1.55, 1.2, 1.0, 0.82];
const FINAL_DRIVE: f32 = 3.7;
const WHEEL_RADIUS: f32 = 0.33;
const IDLE_RPM: f32 = 900.0;
const REDLINE: f32 = 7000.0;

pub struct EngineSound {
    layers: Vec<Layer>,
    gear: usize,
    pub rpm: f32,
    shift: Vec<Sound>,
}

impl EngineSound {
    /// Reads `engines/<name>.td` and `banks/<name>.mc3bank` (e.g. name = "e_350z").
    fn load(audio: &Audio, root: &Path, name: &str) -> Result<EngineSound> {
        let td = std::fs::read_to_string(root.join("engines").join(format!("{name}.td"))).with_context(|| format!("{name}.td"))?;
        let bank = Bank::load(root.join("banks").join(format!("{name}.mc3bank")))?;
        // TD_FILE 3.0 / NUMSOUNDS n / then per sound: NAME, index, flag
        let tokens: Vec<&str> = td.split_whitespace().collect();
        let start = tokens.iter().position(|t| *t == "NUMSOUNDS").map(|i| i + 2).unwrap_or(tokens.len());
        let mut layers = Vec::new();
        for chunk in tokens[start..].chunks(3) {
            let [label, index, _] = chunk else { break };
            let Ok(index) = index.parse::<usize>() else { continue };
            let reference_rpm = match label.split('_').next() {
                Some("IDLE") => IDLE_RPM,
                Some("LOW") => 2500.0,
                Some("MID") => 4500.0,
                Some("HIGH") => 6500.0,
                _ => continue,
            };
            let Some(sound) = bank.sounds.get(index).cloned() else { continue };
            let voice = audio.play(&sound, Group::Effects, 0.0, 1.0, 0.0);
            layers.push(Layer { voice, reference_rpm, tail: label.ends_with("_TAIL") });
        }
        if layers.is_empty() {
            anyhow::bail!("{name}.td has no usable layers");
        }
        let shift = Bank::load(root.join("banks").join("gearshift_z3.mc3bank")).map(|b| b.sounds).unwrap_or_default();
        log::info!("engine sound {name}: {} layers", layers.len());
        Ok(EngineSound { layers, gear: 0, rpm: IDLE_RPM, shift })
    }

    fn update(&mut self, audio: &Audio, speed: f32, throttle: f32, dt: f32) {
        // Automatic gearbox from road speed.
        let wheel_rpm = speed.abs() / WHEEL_RADIUS * 60.0 / std::f32::consts::TAU;
        let mut target = wheel_rpm * GEARS[self.gear] * FINAL_DRIVE;
        if target > 6600.0 && self.gear + 1 < GEARS.len() {
            self.gear += 1;
            if let Some(s) = self.shift.first() {
                audio.play(s, Group::Effects, 0.5, 1.0, 0.0);
            }
            target = wheel_rpm * GEARS[self.gear] * FINAL_DRIVE;
        } else if target < 2600.0 && self.gear > 0 {
            self.gear -= 1;
            target = wheel_rpm * GEARS[self.gear] * FINAL_DRIVE;
        }
        // Clutch slip at low speed: the throttle raises revs.
        if speed.abs() < 6.0 {
            target = target.max(IDLE_RPM + throttle * 3000.0);
        }
        let target = target.clamp(IDLE_RPM, REDLINE);
        self.rpm += (target - self.rpm) * (1.0 - (-dt * 8.0).exp());

        // Crossfade between neighbouring reference RPMs; pitch = rpm / reference.
        let mut refs: Vec<f32> = self.layers.iter().map(|l| l.reference_rpm).collect();
        refs.sort_by(f32::total_cmp);
        refs.dedup();
        for layer in &self.layers {
            let i = refs.iter().position(|r| *r == layer.reference_rpm).unwrap();
            let weight = if self.rpm <= layer.reference_rpm {
                match i.checked_sub(1).map(|p| refs[p]) {
                    Some(lo) => ((self.rpm - lo) / (layer.reference_rpm - lo)).clamp(0.0, 1.0),
                    None => 1.0,
                }
            } else {
                match refs.get(i + 1) {
                    Some(&hi) => ((hi - self.rpm) / (hi - layer.reference_rpm)).clamp(0.0, 1.0),
                    None => 1.0,
                }
            };
            let load = if layer.tail { 0.3 + 0.4 * (1.0 - throttle) } else { 0.35 + 0.65 * throttle };
            let pitch = (self.rpm / layer.reference_rpm).clamp(0.5, 2.0);
            audio.set(layer.voice, weight * load * 0.7, pitch, 0.0);
        }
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
}

/// The engine bank for a car package name: vp_350z_04 -> e_350z, vp_d_cobalt_05 -> e_cobalt.
pub fn engine_bank_for(car: &str) -> String {
    let stem = Path::new(car).file_stem().and_then(|s| s.to_str()).unwrap_or(car).to_lowercase();
    let parts: Vec<&str> = stem.split('_').filter(|p| *p != "vp" && *p != "d" && !p.chars().all(|c| c.is_ascii_digit())).collect();
    format!("e_{}", parts.join("_"))
}

impl GameAudio {
    pub fn new(root: &Path, car: Option<&str>) -> GameAudio {
        Self::with(Audio::new(), root, car)
    }

    pub fn with(audio: Audio, root: &Path, car: Option<&str>) -> GameAudio {
        let engine = car.and_then(|c| {
            let name = engine_bank_for(c);
            EngineSound::load(&audio, root, &name)
                .or_else(|e| {
                    log::warn!("engine sound {name}: {e:#}; using e_template");
                    EngineSound::load(&audio, root, "e_template")
                })
                .map_err(|e| log::warn!("no engine sound: {e:#}"))
                .ok()
        });
        let skid = Bank::load(root.join("banks").join("tireskidsv3.mc3bank"))
            .ok()
            .and_then(|b| b.sounds.into_iter().find(|s| s.loop_start.is_some()))
            .filter(|_| car.is_some())
            .map(|s| audio.play(&s, Group::Effects, 0.0, 1.0, 0.0));
        let impacts = Bank::load(root.join("banks").join("impacts_1.mc3bank")).map(|b| b.sounds.into_iter().take(24).collect()).unwrap_or_default();
        let music = Music::new(root);
        GameAudio { audio, engine, skid, impacts, music, last_speed: 0.0, impact_cooldown: 0.0 }
    }

    pub fn update(&mut self, car: Option<CarSoundState>, dt: f32) {
        self.music.update(&self.audio);
        self.impact_cooldown -= dt;
        let Some(car) = car else { return };
        if let Some(engine) = &mut self.engine {
            engine.update(&self.audio, car.speed, car.throttle, dt);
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
            game.update(Some(CarSoundState { speed, lateral_speed: lateral, throttle }), dt);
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
        let rpm = self.engine.as_ref().map(|e| format!("{:.0} rpm g{}", e.rpm, e.gear + 1)).unwrap_or_default();
        format!("{rpm}  ♪ {}", if self.music.enabled { self.music.title.as_str() } else { "off" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_bank_names() {
        assert_eq!(engine_bank_for("../out/engine/vp_350z_04.glb"), "e_350z");
        assert_eq!(engine_bank_for("vp_d_cobalt_05"), "e_cobalt");
    }
}

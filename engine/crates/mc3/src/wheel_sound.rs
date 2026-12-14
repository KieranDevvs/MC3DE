//! Tyre sounds (audWheel runtime, vtable 0x635110 in SLES_537.17), ported from FUN_005700f0 (skid squeal),
//! FUN_00570638 (surface samples) and FUN_00570960 (suspension bumps). See docs/formats/audio.md "Tyre sounds".
#![allow(dead_code)]

use crate::engine_sound::GAME_DT;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WheelAudio {
    pub skid_sample: String,
    pub tire_chirp_sample: String,
    pub burnout_pre_sample: String,
    pub burnout_post_sample: String,
    pub master_volume: f32,
    pub skid_start_pitch: f32,
    pub skid_end_pitch: f32,
    pub squeal_envelope: [f32; 4],
    pub squeal_frequency_multiplier: f32,
    pub threshold_rpm: f32,
    pub threshold_speed: f32,
    pub skid_two_wheel_pitch: f32,
    pub skid_two_wheel_volume: f32,
    pub suspension_sound_hard: String,
    pub suspension_sound_soft: String,
    pub soft_threshold_velocity: f32,
    pub hard_threshold_velocity: f32,
    pub surf_start_vol: f32,
    pub surf_end_vol: f32,
    pub surf_start_pitch: f32,
    pub surf_end_pitch: f32,
    pub surf_freq_multiplier: f32,
    pub surf_vol_multiplier: f32,
}

/// Per-wheel input (FUN_00570b88): slip (wheel +0x168), suspension value (wheel +0x158 / (SuspensionExtent +
/// SuspensionLimit)), ground contact (wheel +0x171), and from the wheel's surface (+0x138): the sound id (+0x32,
/// −1 with no surface) and the effect byte (+0x50, SndFx).
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelInput {
    pub slip: f32,
    pub suspension: f32,
    pub contact: bool,
    pub sound_id: i32,
    pub fx: u8,
}

/// One `.sndsurfacesoundlistentry` (table 0x6663F8, FUN_004504F0): DriveSample +0x0C, SkidSample +0x2C,
/// PreBurnoutName +0x4C, PostBurnoutName +0x6C, SkidVolume +0x8C.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct SurfaceSoundEntry {
    pub drive_sample: String,
    pub skid_sample: String,
    pub skid_volume: f32,
    pub pre_burnout: String,
    pub post_burnout: String,
}

/// Sound ids 0..12 → entry file names, in the table's order (docs/formats/audio.md "Tyre sounds").
pub const SURFACE_SOUND_FILES: [&str; 13] =
    ["dirt", "dust", "grass", "leaf", "smoke", "snow", "splash", "rock", "grate", "wood", "railroad", "cobble", "stairs"];

/// The surface voices' state this frame (FUN_00570638).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceOutput {
    /// The drive loop (voice +0x84): sample and volume (+0x74); pitch is +0x78 = 1.0. `None` = stopped.
    pub drive: Option<(String, f32)>,
    /// The skid voice's sample from the surface (+0x80, flag +0x43), if it has one.
    pub skid_sample: Option<String>,
    /// The post-burnout voice's sample (+0x90).
    pub post_sample: String,
    /// +0x68: the largest SndFx byte of the wheels (0 on grass), for effects.
    pub fx: i32,
}

/// What the skid voices should do this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct SkidOutput {
    /// Voice volume handed to the sound layer (√(vol·MasterVolume)); `None` = stop both skid voices.
    pub volume: Option<f32>,
    pub pitch: f32,
    /// Sample for the main skid voice (+0x80).
    pub sample: String,
    /// The post-burnout layer (+0x90) may start (burnout amount is falling).
    pub layer_may_start: bool,
    /// Play the chirp one-shot this frame.
    pub chirp: bool,
    /// Suspension one-shot to start this frame, if any.
    pub bump: Option<String>,
}

pub struct WheelSound {
    pub data: WheelAudio,
    /// +0x46: a burnout-release chirp request (FUN_00570BE0, from vehAudio +0x17's latch in FUN_002D10F0).
    pub release_chirp: bool,
    /// +0x58 two-wheel timer, +0x47 chirp pending, +0x48 chirp suppressed (sim +0x18C state).
    two_wheel: f32,
    chirp_pending: bool,
    pub chirp_suppressed: bool,
    /// +0x50 burnout amount (sim +0x150) and +0x54 its previous value.
    burnout: f32,
    previous_burnout: f32,
    /// +0x64 current surface sound id, +0x42 the "fx" state it was chosen with, and the chosen samples.
    surface_id: i32,
    surface_fx_on: bool,
    pub surface: SurfaceOutput,
}

impl WheelSound {
    pub fn new(data: WheelAudio) -> Self {
        let post = data.burnout_post_sample.clone();
        WheelSound {
            data,
            release_chirp: false,
            two_wheel: 0.0,
            chirp_pending: false,
            chirp_suppressed: false,
            burnout: 0.0,
            previous_burnout: 0.0,
            surface_id: i32::MIN,
            surface_fx_on: false,
            surface: SurfaceOutput { post_sample: post, ..Default::default() },
        }
    }

    /// FUN_00570638 (vtable +0x3C, after the skid and suspension updates). `in_fluid` = FUN_00263588 on the car's
    /// fluid object (forces id 6, splash); `entries[id]` = the entry for sound id `id`, if any.
    pub fn update_surface(&mut self, wheels: &[WheelInput], speed: f32, in_fluid: bool, entries: &[Option<SurfaceSoundEntry>]) -> &SurfaceOutput {
        let d = &self.data;
        let n = wheels.len().min(4);
        let fx = wheels[..n].iter().map(|w| w.fx as i32).max().unwrap_or(0);
        let mut id = wheels[..n].iter().filter(|w| w.contact).map(|w| w.sound_id).max().unwrap_or(-1).max(-1);
        if in_fluid {
            id = 6;
        }
        let mut volume = if id < 0 {
            0.0
        } else {
            let v = speed * d.surf_vol_multiplier;
            if 1.0 < v { d.surf_end_vol } else { v * d.surf_end_vol }
        };
        let fx_on = !(fx < 1 || id == 2);
        self.surface.fx = if fx_on { fx } else { 0 };
        if id != self.surface_id || fx_on != self.surface_fx_on {
            self.surface_fx_on = fx_on;
            self.surface_id = id;
            let burning = 0.0 < self.burnout;
            let entry = usize::try_from(id).ok().and_then(|i| entries.get(i)).and_then(|e| e.as_ref());
            let mut drive = None;
            let mut skid = None;
            let mut post = d.burnout_post_sample.clone();
            match entry {
                None => volume = 0.0,
                Some(e) => {
                    if e.drive_sample.is_empty() {
                        volume = 0.0;
                    } else {
                        drive = Some(e.drive_sample.clone());
                    }
                    let s = if burning { &e.pre_burnout } else { &e.skid_sample };
                    if !s.is_empty() {
                        skid = Some(s.clone());
                    }
                    if !burning && !e.post_burnout.is_empty() {
                        post = e.post_burnout.clone();
                    }
                }
            }
            self.surface.skid_sample = skid;
            self.surface.post_sample = post;
            self.surface.drive = drive.map(|s| (s, volume));
        }
        if let Some((_, v)) = &mut self.surface.drive {
            *v = volume;
        }
        if volume == 0.0 {
            if let Some((_, v)) = &mut self.surface.drive {
                *v = 0.0;
            }
        }
        &self.surface
    }

    /// vt+0x24 FUN_0056FFB8 (the vehAudio reset): +0x50 / +0x54 (burnout and its previous value), +0x58 (two-wheel
    /// timer), +0x60 (the RPM input, set again before each update) and +0x68 (the SndFx) zeroed, the bytes +0x40..+0x48
    /// cleared (+0x42 the surface's fx state, +0x43 the surface skid sample in use, +0x44 / +0x45 the burnout states,
    /// +0x46 the release chirp, +0x47 / +0x48 the two-wheel chirp), and the six voices stopped (by the caller). The
    /// surface id +0x64 is kept, so the surface samples are chosen again only when the id or fx state changes.
    pub fn reset(&mut self) {
        self.burnout = 0.0;
        self.previous_burnout = 0.0;
        self.two_wheel = 0.0;
        self.surface.fx = 0;
        self.surface_fx_on = false;
        self.surface.skid_sample = None;
        self.release_chirp = false;
        self.chirp_pending = false;
        self.chirp_suppressed = false;
    }

    /// One frame (FUN_00570a88 order: speed; flags (+0x30); skid (+0x38); suspension (+0x40); then +0x54 = +0x50).
    /// `x` is the engine sound's smoothed normalised RPM (vehAudio +0x18); `speed` in m/s.
    pub fn update(&mut self, wheels: &[WheelInput], speed: f32, x: f32, burnout: f32, bumps_ready: (bool, bool)) -> SkidOutput {
        let d = &self.data;
        self.burnout = burnout;
        // FUN_00570b28: +0x44 burnout active, +0x45 burnout not falling.
        let burning = 0.0 < self.burnout;
        let not_falling = self.previous_burnout <= self.burnout;
        let n = wheels.len().min(4);
        let contacts = wheels[..n].iter().filter(|w| w.contact).count();
        let mut s: f32 = wheels[..n].iter().map(|w| (w.slip - 0.5).max(0.0)).sum();
        // The skid voice keeps the surface's skid sample (set by the last surface update) when there is one.
        let sample = match &self.surface.skid_sample {
            Some(s) => s.clone(),
            None if burning => d.burnout_pre_sample.clone(),
            None => d.skid_sample.clone(),
        };
        let mut out = SkidOutput { volume: None, pitch: 0.0, sample, layer_may_start: !not_falling, chirp: false, bump: None };
        // FUN_005700F0's start (0x570110): a pending release chirp plays the chirp voice (+0x7C, at the car, volume 1,
        // vt+0x10) unless FUN_005700B8 finds every one of the four wheel records with a surface sound id (none −1),
        // then +0x46 is cleared.
        if std::mem::take(&mut self.release_chirp) && wheels.iter().take(4).any(|w| w.sound_id == -1) {
            out.chirp = true;
        }

        if contacts == 0 {
            self.previous_burnout = self.burnout;
            out.bump = self.bump(wheels, bumps_ready);
            return out;
        }
        s *= 1.33 / n as f32;
        if contacts == 2 && n == 4 {
            self.two_wheel += GAME_DT * 4.0;
            if 2.0 < self.two_wheel {
                self.two_wheel = 2.0;
                self.chirp_pending = !self.chirp_suppressed;
            }
        } else if 0.0 < self.two_wheel {
            self.two_wheel -= GAME_DT * 4.0;
            if self.chirp_pending {
                out.chirp = true;
                self.chirp_pending = false;
            }
        }
        let gated = x < d.threshold_rpm && speed * 2.237 < d.threshold_speed;
        let b = if 0.5 < self.burnout { self.burnout - 0.375 } else { self.burnout * 0.25 };
        if s < b {
            s = b;
        }
        let mut vol = 0.0;
        if s != 0.0 && !gated {
            let i = (s * 3.0) as i32;
            vol = if i < 3 {
                let i = i.max(0) as usize;
                // The game interpolates with s·6 − i (not s·3 − i).
                d.squeal_envelope[i] + (d.squeal_envelope[i + 1] - d.squeal_envelope[i]) * (s * 6.0 - i as f32)
            } else {
                d.squeal_envelope[3]
            };
        }
        vol = vol.min(1.0);
        let mut pitch = d.skid_start_pitch + (d.skid_end_pitch - d.skid_start_pitch) * (s * d.squeal_frequency_multiplier).clamp(0.0, 1.0);
        if 0.0 < self.two_wheel && !gated {
            let k = if 1.0 < self.two_wheel { 2.0 - self.two_wheel } else { self.two_wheel };
            pitch += (d.skid_two_wheel_pitch - pitch) * k;
            vol += (d.skid_two_wheel_volume - vol) * k;
        }
        out.pitch = pitch;
        if 0.005 <= vol {
            out.volume = Some((vol * d.master_volume).max(0.0).sqrt());
        }
        out.bump = self.bump(wheels, bumps_ready);
        self.previous_burnout = self.burnout;
        out
    }

    /// FUN_00570960: sum of contacted wheels' suspension values against the soft/hard thresholds. A sound only
    /// starts when its voice is idle (`ready` = (soft idle, hard idle)).
    fn bump(&self, wheels: &[WheelInput], (soft_ready, hard_ready): (bool, bool)) -> Option<String> {
        let d = &self.data;
        let sum: f32 = wheels.iter().take(4).filter(|w| w.contact).map(|w| w.suspension).sum();
        if d.soft_threshold_velocity < sum {
            if d.hard_threshold_velocity < sum {
                if hard_ready {
                    return Some(d.suspension_sound_hard.clone());
                }
            } else if soft_ready {
                return Some(d.suspension_sound_soft.clone());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> WheelAudio {
        WheelAudio {
            skid_sample: "TireSkidsV3:HUD_SKID_CORNERING".into(),
            tire_chirp_sample: "TireSkidsV3:CHIRP".into(),
            burnout_pre_sample: "TireSkidsV3:HUD_PRE_BURNOUT".into(),
            burnout_post_sample: "TireSkidsV3:HUD_POST_BURNOUT".into(),
            master_volume: 1.0,
            skid_start_pitch: 0.8,
            skid_end_pitch: 1.0,
            squeal_envelope: [0.7, 0.82, 0.91, 1.0],
            squeal_frequency_multiplier: 2.0,
            threshold_rpm: 0.625,
            threshold_speed: 25.0,
            skid_two_wheel_pitch: 0.89,
            skid_two_wheel_volume: 0.55,
            suspension_sound_hard: "H".into(),
            suspension_sound_soft: "S".into(),
            soft_threshold_velocity: 10.0,
            hard_threshold_velocity: 20.0,
            surf_start_vol: 0.0,
            surf_end_vol: 1.0,
            surf_start_pitch: 0.9,
            surf_end_pitch: 1.0,
            surf_freq_multiplier: 1.0,
            surf_vol_multiplier: 0.05,
        }
    }

    fn wheels(slip: f32) -> [WheelInput; 4] {
        [WheelInput { slip, suspension: 0.0, contact: true, sound_id: -1, fx: 0 }; 4]
    }

    #[test]
    fn a_release_chirp_plays_once_unless_every_wheel_has_a_surface_sound() {
        let mut w = WheelSound::new(data());
        w.release_chirp = true;
        assert!(w.update(&wheels(0.0), 10.0, 0.5, 0.0, (true, true)).chirp);
        assert!(!w.update(&wheels(0.0), 10.0, 0.5, 0.0, (true, true)).chirp);
        // Four wheels on surfaces with sounds (FUN_005700B8 = 1): the request is dropped.
        let mut dirt = wheels(0.0);
        dirt.iter_mut().for_each(|x| x.sound_id = 0);
        w.release_chirp = true;
        assert!(!w.update(&dirt, 10.0, 0.5, 0.0, (true, true)).chirp);
        assert!(!w.release_chirp);
    }

    #[test]
    fn no_slip_is_silent_and_slow_low_rpm_is_gated() {
        let mut w = WheelSound::new(data());
        assert_eq!(w.update(&wheels(0.4), 30.0, 0.8, 0.0, (true, true)).volume, None);
        // Slip above 0.5 but below ThresholdRPM and 25 mph: gated.
        assert_eq!(w.update(&wheels(1.0), 5.0, 0.2, 0.0, (true, true)).volume, None);
    }

    #[test]
    fn squeal_follows_envelope_and_pitch_range() {
        let mut w = WheelSound::new(data());
        // slip 0.6 on 4 wheels: s = 4·0.1·1.33/4 = 0.133; i = 0; vol = 0.7 + 0.12·(0.798) ; pitch = 0.8 + 0.2·0.266
        let out = w.update(&wheels(0.6), 30.0, 0.8, 0.0, (true, true));
        let s = 0.4f32 * 1.33 / 4.0;
        let vol = 0.7 + (0.82 - 0.7) * (s * 6.0);
        assert!((out.volume.unwrap() - vol.sqrt()).abs() < 1e-5);
        assert!((out.pitch - (0.8 + 0.2 * (s * 2.0))).abs() < 1e-5);
        assert_eq!(out.sample, "TireSkidsV3:HUD_SKID_CORNERING");
    }

    #[test]
    fn surface_drive_loop_follows_the_contact_surface_and_speed() {
        let mut w = WheelSound::new(data());
        let mut entries: Vec<Option<SurfaceSoundEntry>> = vec![None; 13];
        entries[2] = Some(SurfaceSoundEntry {
            drive_sample: "Surfaces_MC3:TIRES_GRASS".into(),
            skid_sample: "Surfaces_MC3:TIRES_GRASS_SKID".into(),
            skid_volume: 1.0,
            pre_burnout: "Surfaces_MC3:TIRES_GRASS_SKID".into(),
            post_burnout: "Surfaces_MC3:TIRES_GRASS_SKID".into(),
        });
        let grass = WheelInput { slip: 0.0, suspension: 0.0, contact: true, sound_id: 2, fx: 3 };
        let road = WheelInput { sound_id: -1, ..grass };
        // 10 m/s · SurfVolMultiplier 0.05 = 0.5 of SurfEndVol 1.0; the grass id suppresses the fx value.
        let out = w.update_surface(&[grass; 4], 10.0, false, &entries).clone();
        assert_eq!(out.drive, Some(("Surfaces_MC3:TIRES_GRASS".into(), 0.5)));
        assert_eq!(out.skid_sample.as_deref(), Some("Surfaces_MC3:TIRES_GRASS_SKID"));
        assert_eq!(out.fx, 0);
        // Fast: capped at SurfEndVol. The skid voice now uses the surface sample.
        assert_eq!(w.update_surface(&[grass; 4], 40.0, false, &entries).drive.as_ref().map(|d| d.1), Some(1.0));
        assert_eq!(w.update(&[grass; 4], 40.0, 1.0, 0.0, (true, true)).sample, "Surfaces_MC3:TIRES_GRASS_SKID");
        // Back on the road (no entry): the loop stops and the default skid sample returns.
        let out = w.update_surface(&[road; 4], 40.0, false, &entries).clone();
        assert_eq!((out.drive, out.skid_sample), (None, None));
    }

    #[test]
    fn suspension_thresholds_pick_soft_or_hard() {
        let w = WheelSound::new(data());
        let mut ws = wheels(0.0);
        ws.iter_mut().for_each(|w| w.suspension = 3.0);
        assert_eq!(w.bump(&ws, (true, true)), Some("S".into()));
        ws.iter_mut().for_each(|w| w.suspension = 6.0);
        assert_eq!(w.bump(&ws, (true, true)), Some("H".into()));
    }
}

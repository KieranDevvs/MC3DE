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
/// SuspensionLimit)) and ground contact (wheel +0x171).
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelInput {
    pub slip: f32,
    pub suspension: f32,
    pub contact: bool,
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
    /// +0x58 two-wheel timer, +0x47 chirp pending, +0x48 chirp suppressed (sim +0x18C state).
    two_wheel: f32,
    chirp_pending: bool,
    pub chirp_suppressed: bool,
    /// +0x50 burnout amount (sim +0x150) and +0x54 its previous value.
    burnout: f32,
    previous_burnout: f32,
}

impl WheelSound {
    pub fn new(data: WheelAudio) -> Self {
        WheelSound { data, two_wheel: 0.0, chirp_pending: false, chirp_suppressed: false, burnout: 0.0, previous_burnout: 0.0 }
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
        let sample = if burning { d.burnout_pre_sample.clone() } else { d.skid_sample.clone() };
        let mut out = SkidOutput { volume: None, pitch: 0.0, sample, layer_may_start: !not_falling, chirp: false, bump: None };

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
        [WheelInput { slip, suspension: 0.0, contact: true }; 4]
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
    fn suspension_thresholds_pick_soft_or_hard() {
        let w = WheelSound::new(data());
        let mut ws = wheels(0.0);
        ws.iter_mut().for_each(|w| w.suspension = 3.0);
        assert_eq!(w.bump(&ws, (true, true)), Some("S".into()));
        ws.iter_mut().for_each(|w| w.suspension = 6.0);
        assert_eq!(w.bump(&ws, (true, true)), Some("H".into()));
    }
}

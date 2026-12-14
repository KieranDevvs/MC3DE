//! Collision sounds (audImpact runtime, vtable 0x632A80 in SLES_537.17): impact tiers (FUN_0044E908), scrape
//! loop and explosion (FUN_0044E660). See docs/formats/audio.md "Collision sounds".
#![allow(dead_code)]

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ImpactTier {
    pub sound_name: String,
    pub min_volume: f32,
    pub max_volume: f32,
    pub max_force: f32,
    pub near_distance: f32,
    pub far_distance: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ImpactAudio {
    pub explode_sound: String,
    pub scrape_sound: String,
    pub tiers: Vec<ImpactTier>,
}

/// Scrape constants (DAT_00619350..68): start speed, volume range and full-volume speed, pitch range and
/// full-pitch speed.
const SCRAPE_MIN_SPEED: f32 = 5.0;
const SCRAPE_VOL: (f32, f32) = (0.3, 0.7);
const SCRAPE_VOL_SPEED: f32 = 50.0;
const SCRAPE_PITCH: (f32, f32) = (0.6, 1.0);
const SCRAPE_PITCH_SPEED: f32 = 100.0;

/// What the collision voices should do this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImpactOutput {
    /// Impact one-shot: tier index and voice volume.
    pub impact: Option<(usize, f32)>,
    /// Scrape loop: `Some((volume, Option<pitch>))` keeps it playing (pitch only updates while scraping);
    /// `None` = stop it.
    pub scrape: Option<(f32, Option<f32>)>,
    /// Start the scrape loop if it is idle.
    pub scrape_start: bool,
    pub explode: bool,
}

#[derive(Clone, Debug)]
pub struct ImpactSound {
    pub data: ImpactAudio,
    /// +0x0C force, +0x28 scraping, +0x29 impact pending, +0x2A explosion pending.
    force: f32,
    scraping: bool,
    pending: bool,
    explode: bool,
    /// +0x2C scrape frames, +0x30 scrape fade (1.0 while scraping), +0x34 fade volume scale (set to 0 by the
    /// constructor; no writer traced yet).
    scrape_frames: u32,
    fade: f32,
    pub fade_scale: f32,
    scrape_active: bool,
}

impl ImpactSound {
    pub fn new(data: ImpactAudio) -> Self {
        ImpactSound { data, force: 0.0, scraping: false, pending: false, explode: false, scrape_frames: 0, fade: 0.0, fade_scale: 0.0, scrape_active: false }
    }

    /// vt+0x14 FUN_0044E618 (the vehAudio reset): +0x28 scraping, +0x29 impact pending and +0x2A explosion pending
    /// cleared; the voices keep playing.
    pub fn reset_flags(&mut self) {
        self.scraping = false;
        self.pending = false;
        self.explode = false;
    }

    /// FUN_0044E628 (vtable +0x18): a collision with `force`, `scraping` while sliding along a wall.
    pub fn hit(&mut self, force: f32, scraping: bool) {
        self.force = force;
        self.pending = true;
        self.scraping = scraping;
    }

    pub fn explode(&mut self) {
        self.explode = true;
    }

    /// FUN_0044E908 (vtable +0x20): the first tier whose MaxForce exceeds the force (else the last, at its
    /// MaxForce − 1); volume = Min + (Max − Min)·(MaxForce − force) / MaxForce.
    pub fn tier_for(&self, force: f32) -> (usize, f32) {
        let (i, force) = match self.data.tiers.iter().position(|t| force < t.max_force) {
            Some(i) => (i, force),
            None => {
                let last = self.data.tiers.len() - 1;
                (last, self.data.tiers[last].max_force - 1.0)
            }
        };
        let t = &self.data.tiers[i];
        (i, t.min_volume + (t.max_volume - t.min_volume) * ((t.max_force - force) / t.max_force))
    }

    /// FUN_0044E660 (vtable +0x10), with the car's velocity (FUN_0044E640).
    pub fn update(&mut self, velocity_len: f32) -> ImpactOutput {
        let mut out = ImpactOutput::default();
        let mut play_impact = false;
        if self.explode {
            self.scraping = false;
        } else if !self.scraping {
            play_impact = self.pending;
        }
        if velocity_len <= SCRAPE_MIN_SPEED {
            self.scraping = false;
        }
        if !self.scraping {
            if self.scrape_active && 0.3 < self.fade {
                self.fade -= 0.1;
                if self.fade <= 0.3 {
                    self.scrape_frames = 0;
                    self.scrape_active = false;
                } else {
                    out.scrape = Some((self.fade * self.fade_scale, None));
                }
            }
        } else {
            let t = if SCRAPE_VOL_SPEED <= velocity_len { 1.0 } else { (velocity_len - SCRAPE_MIN_SPEED) / (SCRAPE_VOL_SPEED - SCRAPE_MIN_SPEED) };
            if self.scrape_frames == 0 {
                play_impact = true;
            }
            self.scrape_frames += 1;
            out.scrape_start = true;
            self.scrape_active = true;
            self.fade = 1.0;
            let p = if velocity_len < SCRAPE_PITCH_SPEED {
                if SCRAPE_MIN_SPEED < velocity_len { (velocity_len - SCRAPE_MIN_SPEED) / (SCRAPE_PITCH_SPEED - SCRAPE_MIN_SPEED) } else { 0.0 }
            } else {
                1.0
            };
            out.scrape = Some((SCRAPE_VOL.0 + t * (SCRAPE_VOL.1 - SCRAPE_VOL.0), Some(SCRAPE_PITCH.0 + p * (SCRAPE_PITCH.1 - SCRAPE_PITCH.0))));
        }
        if play_impact && !self.data.tiers.is_empty() {
            out.impact = Some(self.tier_for(self.force));
        }
        out.explode = self.explode;
        self.explode = false;
        self.pending = false;
        self.scraping = false;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> ImpactAudio {
        let tier = |n: &str, min, max, f| ImpactTier { sound_name: n.into(), min_volume: min, max_volume: max, max_force: f, near_distance: 8.0, far_distance: 35.0 };
        ImpactAudio {
            explode_sound: "Hud_MC3:EXPLOSION".into(),
            scrape_sound: "Hud_MC3:HUD_SCRAPE".into(),
            tiers: vec![tier("IMPACT_SMALL", 0.5, 0.7, 8000.0), tier("IMPACT_MEDIUM", 0.6, 0.9, 18000.0), tier("IMPACT_LARGE", 0.98, 1.0, 30000.0)],
        }
    }

    #[test]
    fn tier_by_force_with_inverse_volume() {
        let s = ImpactSound::new(data());
        assert_eq!(s.tier_for(0.0), (0, 0.7));
        let (i, v) = s.tier_for(9000.0);
        assert_eq!(i, 1);
        assert!((v - (0.6 + 0.3 * (9000.0 / 18000.0))).abs() < 1e-6);
        assert_eq!(s.tier_for(50000.0).0, 2);
    }

    #[test]
    fn hit_plays_once_and_scrape_starts_with_an_impact() {
        let mut s = ImpactSound::new(data());
        s.hit(4000.0, false);
        assert!(s.update(10.0).impact.is_some());
        assert!(s.update(10.0).impact.is_none());
        s.hit(4000.0, true);
        let out = s.update(27.5);
        assert!(out.impact.is_some(), "the first scrape frame also plays the impact");
        assert_eq!(out.scrape, Some((0.5, Some(0.6 + 0.4 * (22.5 / 95.0)))));
    }
}

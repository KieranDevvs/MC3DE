//! Glow tunes (glow.md): `tune/effects/<city>_<time>_<weather>.mcglow` (`mcGlow`: sun and car-light glow / star sizes
//! and colours, the glow manager FUN_0024CDC8) and `tune/hdr/<city>_<time>_<weather>_hdrparam<N>.mcfbglowparams`
//! (`mcFbGlowParams`: the frame-buffer glow), and the starfield tunes `tune/effects/<variant>.mcstarfield`. Read as their key → values pairs, checked against every key the shipped
//! files use and its arity; the drawing that uses them is R-12 / R-15.

use crate::tune::Tune;
use anyhow::{bail, Result};

/// (key, number of values) for `mcGlow`.
pub const MC_GLOW_KEYS: &[(&str, usize)] = &[
    ("sm_distMod", 1), ("sm_fov", 1), ("sm_currentBrightVal", 1), ("sm_currentFoggyVal", 1),
    ("m_sunColor1", 4), ("m_sunColor2", 4), ("m_sunSize1", 1), ("m_sunSize2", 1), ("m_sunElevation", 1), ("m_sunRot", 1),
    ("m_numDownSamples", 1),
    ("m_tailLightStarSize", 1), ("m_tailLightGlowSize", 1), ("m_brakeLightStarSize", 1), ("m_brakeLightGlowSize", 1),
    ("m_tailLightStarSizeAmbient", 1), ("m_tailLightGlowSizeAmbient", 1), ("m_brakeLightStarSizeAmbient", 1),
    ("m_brakeLightGlowSizeAmbient", 1), ("m_headLightStarSize", 1), ("m_headLightGlowSize", 1),
    ("m_headLightStarSizeAmbient", 1), ("m_headLightGlowSizeAmbient", 1), ("m_headLightColor", 4),
    ("m_tailLightStarSizeOpponent", 1), ("m_tailLightGlowSizeOpponent", 1), ("m_tailLightGlowAlphaOpponent", 1),
    ("m_tailLightStarAlphaOpponent", 1), ("m_brakeLightStarSizeOpponent", 1), ("m_brakeLightGlowSizeOpponent", 1),
    ("m_brakeLightGlowAlphaOpponent", 1), ("m_brakeLightStarAlphaOpponent", 1),
    ("m_tailLightColor", 4), ("m_tailLightGlowColor", 4), ("m_tailLightStarColor", 4), ("m_tailLightGlowColorAmbient", 4),
    ("m_tailLightStarColorAmbient", 4), ("m_brakeLightColor", 4), ("m_brakeLightGlowColor", 4), ("m_brakeLightStarColor", 4),
    ("m_brakeLightGlowColorAmbient", 4), ("m_brakeLightStarColorAmbient", 4),
    ("m_turnSignalColor", 4), ("m_turnSignalGlowSize", 1), ("m_turnSignalStarSize", 1),
    ("m_ambientHeadlightColors_0", 4), ("m_ambientHeadlightColors_1", 4), ("m_ambientHeadlightColors_2", 4),
    ("m_ambientHeadlightColors_3", 4),
];

/// (key, number of values) for `mcFbGlowParams`.
pub const MC_FB_GLOW_KEYS: &[(&str, usize)] = &[
    ("m_minLevels", 4), ("m_addSmooth", 1), ("m_blurRadius", 1), ("m_numGaussians", 1), ("radius_scale0", 1), ("amp0", 1),
    ("radius_scale1", 1), ("amp1", 1), ("m_baseAtten", 1), ("m_horizAlpha", 1), ("m_vertAlpha", 1), ("m_useFbAlpha", 1),
];

/// (key, number of values) for `mcStarfield` (`m_sizeMod` +0x17C4, `m_colorMod` +0x17D0, FUN_0025CAA0; the starfield is
/// never drawn, F-25).
pub const MC_STARFIELD_KEYS: &[(&str, usize)] = &[("m_sizeMod", 1), ("m_colorMod", 4)];

/// A glow tune: its block name and values, keyed as in the file.
#[derive(Clone, Debug)]
pub struct GlowTune {
    pub kind: String,
    tune: Tune,
}

impl GlowTune {
    /// Parses an `mcGlow` or `mcFbGlowParams` tune; unknown keys or wrong arities are errors.
    pub fn parse(text: &str) -> Result<GlowTune> {
        let tune = Tune::parse(text);
        let keys = match tune.kind.as_str() {
            "mcGlow" => MC_GLOW_KEYS,
            "mcFbGlowParams" => MC_FB_GLOW_KEYS,
            "mcStarfield" => MC_STARFIELD_KEYS,
            other => bail!("not a glow tune ({other})"),
        };
        for &(key, n) in keys {
            if let Some(v) = tune.get(key)
                && v.len() != n
            {
                bail!("{key}: {} values, expected {n}", v.len());
            }
        }
        for line in text.lines() {
            let mut w = line.split_whitespace();
            let (Some(key), Some(_)) = (w.next(), w.next()) else { continue };
            if key == "type:" || key == tune.kind || key == "{" || key == "}" {
                continue;
            }
            if !keys.iter().any(|&(k, _)| k == key) {
                bail!("unknown {} key {key}", tune.kind);
            }
        }
        Ok(GlowTune { kind: tune.kind.clone(), tune })
    }

    /// A key's values (None when the file leaves it at the class default).
    pub fn values(&self, key: &str) -> Option<Vec<f32>> {
        self.tune.get(key).map(|v| v.iter().filter_map(|s| s.parse().ok()).collect())
    }

    pub fn f32(&self, key: &str) -> Option<f32> {
        self.values(key).and_then(|v| v.first().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_glow_tunes_parse() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        let mut counts = (0, 0, 0);
        for (dir, ext) in [("effects", "mcglow"), ("hdr", "mcfbglowparams"), ("effects", "mcstarfield")] {
            let Ok(entries) = crate::fs::read_dir(root.join(dir)) else { continue };
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == ext) {
                    let g = GlowTune::parse(&String::from_utf8_lossy(&crate::overlay::read(&p).unwrap())).unwrap_or_else(|err| panic!("{}: {err:#}", p.display()));
                    if ext == "mcstarfield" {
                        counts.2 += 1;
                        assert!(g.f32("m_sizeMod").is_some(), "{}", p.display());
                    } else if ext == "mcglow" {
                        counts.0 += 1;
                        assert!(g.f32("m_sunSize2").is_some(), "{}", p.display());
                    } else {
                        counts.1 += 1;
                        assert_eq!(g.values("m_minLevels").map(|v| v.len()), Some(4), "{}", p.display());
                    }
                }
            }
        }
        if counts != (0, 0, 0) {
            assert_eq!(counts, (54, 39, 54));
        }
    }
}

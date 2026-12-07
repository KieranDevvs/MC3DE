//! The game's text tune format ("type: a" files: `.camtrackcs`, `.carcfg`, `.vehicle`, `.mcgarage`, ...):
//!
//! ```text
//! type: a
//! camTrackCS {
//!   BlendTime 0.329997
//!   TrackTo 0.000000	1.509997	0.000000
//! }
//! ```
//! One block with `Key value...` lines. Nested blocks are flattened with `Outer.Inner` key prefixes.

use anyhow::{Context, Result};
use glam::Vec3;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Tune {
    /// The block name, e.g. "camTrackCS".
    pub kind: String,
    values: HashMap<String, Vec<String>>,
}

impl Tune {
    pub fn load(path: impl AsRef<Path>) -> Result<Tune> {
        let path = path.as_ref();
        let text = crate::overlay::read(path).with_context(|| format!("reading {}", path.display()))?;
        Ok(Tune::parse(&String::from_utf8_lossy(&text)))
    }

    pub fn parse(text: &str) -> Tune {
        let mut tune = Tune::default();
        let mut stack: Vec<String> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("type:") || line.starts_with("//") {
                continue;
            }
            if line == "}" {
                stack.pop();
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(key) = parts.next() else { continue };
            let rest: Vec<String> = parts.map(str::to_owned).collect();
            if rest.last().map(String::as_str) == Some("{") || key.ends_with('{') {
                let name = key.trim_end_matches('{').to_owned();
                if tune.kind.is_empty() && stack.is_empty() {
                    tune.kind = name.clone();
                }
                stack.push(name);
                continue;
            }
            let prefix = if stack.len() > 1 { format!("{}.", stack[1..].join(".")) } else { String::new() };
            tune.values.insert(format!("{prefix}{key}"), rest);
        }
        tune
    }

    pub fn get(&self, key: &str) -> Option<&[String]> {
        self.values.get(key).map(Vec::as_slice)
    }

    pub fn f32(&self, key: &str, default: f32) -> f32 {
        self.get(key).and_then(|v| v.first()).and_then(|s| s.parse().ok()).unwrap_or(default)
    }

    pub fn vec3(&self, key: &str, default: Vec3) -> Vec3 {
        match self.get(key) {
            Some([x, y, z, ..]) => Vec3::new(x.parse().unwrap_or(default.x), y.parse().unwrap_or(default.y), z.parse().unwrap_or(default.z)),
            _ => default,
        }
    }

    pub fn bool(&self, key: &str, default: bool) -> bool {
        self.get(key).and_then(|v| v.first()).map(|s| s != "0").unwrap_or(default)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_camera_tune() {
        let t = Tune::parse("type: a\ncamTrackCS {\n  BlendTime 0.329997 \n  TrackTo 0.000000\t1.509997\t0.000000 \n  ApproachOn 1 \n}\n");
        assert_eq!(t.kind, "camTrackCS");
        assert!((t.f32("BlendTime", 0.0) - 0.33).abs() < 1e-3);
        assert!((t.vec3("TrackTo", Vec3::ZERO).y - 1.51).abs() < 1e-3);
        assert!(t.bool("ApproachOn", false));
        assert_eq!(t.f32("Missing", 7.0), 7.0);
    }
}

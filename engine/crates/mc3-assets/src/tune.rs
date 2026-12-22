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

use crate::fs::OnDisk as _;
use anyhow::{Context, Result};
use glam::Vec3;
use std::collections::HashMap;
use std::path::Path;

/// The path of a `.ui` layout tune as the front end's menu container finds it (F-91, frontend.md "`.ui` files"):
/// `tune/ui/<lang>/<name>.ui` (`tune/ui/ingame/<lang>/…` in a race, FUN_00344B98), the folder of the current
/// language (container +0xAC + lang·0x10, FUN_0041E228), or the English folder (slot 0) when the file is not there
/// (FUN_0041E240, fallback flag +0xA4 set by the container's setup).
pub fn ui_path(tune_dir: &Path, ingame: bool, lang: &str, name: &str) -> std::path::PathBuf {
    let mut dir = tune_dir.join("ui");
    if ingame {
        dir.push("ingame");
    }
    let file = format!("{}.ui", name.trim_end_matches(".ui"));
    let own = dir.join(lang).join(&file);
    if crate::overlay::resolve(&own).file_on_disk() { own } else { dir.join("en").join(file) }
}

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

    pub fn set_i16_list(&mut self, key: &str, values: &[i16]) {
        self.values.insert(key.into(), values.iter().map(i16::to_string).collect());
    }

    pub fn set_i32(&mut self, key: &str, value: i32) {
        self.values.insert(key.into(), vec![value.to_string()]);
    }

    pub fn set_f32(&mut self, key: &str, value: f32) {
        self.values.insert(key.into(), vec![value.to_string()]);
    }

    pub fn i32(&self, key: &str, default: i32) -> i32 {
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

    #[test]
    fn ui_files_fall_back_to_english() {
        let root = std::env::temp_dir().join(format!("mc3_ui_{}", std::process::id()));
        for (l, f) in [("en", "a.ui"), ("en", "b.ui"), ("fr", "a.ui")] {
            crate::fs::create_dir_all(root.join("ui").join("ingame").join(l)).unwrap();
            crate::fs::write(root.join("ui").join("ingame").join(l).join(f), "type: a").unwrap();
        }
        let ig = root.join("ui").join("ingame");
        assert_eq!(ui_path(&root, true, "fr", "a"), ig.join("fr").join("a.ui"));
        assert_eq!(ui_path(&root, true, "fr", "b.ui"), ig.join("en").join("b.ui"));
        assert_eq!(ui_path(&root, false, "de", "c"), root.join("ui").join("en").join("c.ui"));
        let _ = crate::fs::remove_dir_all(&root);
    }
}

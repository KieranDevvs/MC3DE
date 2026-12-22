//! Mod overrides (PC-06): folders laid out like the exported data folder (`out/engine`) whose files replace the
//! exported ones. `set(base, mods)` is called once at start-up; every engine file read goes through `resolve`
//! (or `read` / `read_to_string`), which maps a path under `base` to the first mod folder holding the same
//! relative path. Only existing files are replaced: a mod cannot add files the engine looks for by listing a
//! folder (those listings read the exported folder). With no mods set every path is used as it is.

use crate::fs::OnDisk as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Overlay {
    base: PathBuf,
    mods: Vec<PathBuf>,
}

static OVERLAY: OnceLock<Overlay> = OnceLock::new();

fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Sets the exported data folder and the mod folders (earlier ones win). Only the first call takes effect.
pub fn set(base: &Path, mods: Vec<PathBuf>) {
    let mods: Vec<PathBuf> = mods.iter().map(|m| absolute(m)).collect();
    for m in &mods {
        if m.dir_on_disk() {
            log::info!("mods: {}", m.display());
        } else {
            log::warn!("mods: {} is not a folder", m.display());
        }
    }
    let _ = OVERLAY.set(Overlay { base: absolute(base), mods });
}

/// The relative path of `path` under `base`, compared component by component (case-insensitively on Windows).
fn relative(base: &Path, path: &Path) -> Option<PathBuf> {
    let mut b = base.components();
    let mut p = path.components();
    loop {
        match b.next() {
            None => return Some(p.collect()),
            Some(bc) => {
                let pc = p.next()?;
                let same = if cfg!(windows) {
                    bc.as_os_str().to_string_lossy().eq_ignore_ascii_case(&pc.as_os_str().to_string_lossy())
                } else {
                    bc == pc
                };
                if !same {
                    return None;
                }
            }
        }
    }
}

fn pick(o: &Overlay, path: &Path) -> Option<PathBuf> {
    let rel = relative(&o.base, &absolute(path))?;
    if rel.as_os_str().is_empty() {
        return None;
    }
    o.mods.iter().map(|m| m.join(&rel)).find(|p| p.file_on_disk())
}

/// The file to read for `path`: a mod's copy when one exists, else `path` itself.
pub fn resolve(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    match OVERLAY.get() {
        Some(o) if !o.mods.is_empty() => pick(o, path).unwrap_or_else(|| path.to_path_buf()),
        _ => path.to_path_buf(),
    }
}

/// `crate::fs::read` through the overrides.
pub fn read(path: impl AsRef<Path>) -> std::io::Result<Vec<u8>> {
    crate::fs::read(resolve(path))
}

/// `crate::fs::read_to_string` through the overrides.
pub fn read_to_string(path: impl AsRef<Path>) -> std::io::Result<String> {
    crate::fs::read_to_string(resolve(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mod_file_replaces_the_exported_one() {
        let root = std::env::temp_dir().join(format!("mc3_overlay_{}", std::process::id()));
        let (base, m) = (root.join("engine"), root.join("mods").join("a"));
        crate::fs::create_dir_all(base.join("tune")).unwrap();
        crate::fs::create_dir_all(m.join("tune")).unwrap();
        crate::fs::write(base.join("tune").join("x.txt"), "base").unwrap();
        crate::fs::write(base.join("tune").join("y.txt"), "base").unwrap();
        crate::fs::write(m.join("tune").join("x.txt"), "mod").unwrap();
        let o = Overlay { base: absolute(&base), mods: vec![absolute(&m)] };
        assert_eq!(pick(&o, &base.join("tune").join("x.txt")), Some(absolute(&m).join("tune").join("x.txt")));
        assert_eq!(pick(&o, &base.join("tune").join("y.txt")), None, "no mod copy");
        assert_eq!(pick(&o, &root.join("elsewhere.txt")), None, "outside the data folder");
        let _ = crate::fs::remove_dir_all(&root);
    }
}

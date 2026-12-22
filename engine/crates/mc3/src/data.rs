//! Where the exported game data lives (E-06).
//!
//! `mc3de setup` writes the engine assets to `out/engine` (cities, collision, cars, `audio/`, `strings/`) and the
//! raw tunes to `out/assets/tune`. The engine finds that folder from, in order: `--data <dir>`, the `MC3_DATA`
//! environment variable, or the first `out/engine` (or a folder that is itself the engine data) found walking up
//! from the working directory and from the executable's directory. Scene, car and collision arguments may then be
//! short names (`atlanta_midnight_clear`, `vp_350z_04`) instead of paths.

use mc3_assets::fs::OnDisk as _;
use std::path::{Path, PathBuf};

/// A file every engine export contains (the first city's collision), used to recognise the data folder.
const MARKER: &str = "atlanta_collision.glb";

/// The engine data folder, if one can be found.
pub fn locate(explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return Some(PathBuf::from(dir));
    }
    if let Ok(dir) = std::env::var("MC3_DATA") {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    let mut starts = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        starts.push(exe_dir);
    }
    starts.iter().find_map(|start| search_up(start))
}

fn search_up(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|dir| {
        [dir.to_path_buf(), dir.join("out").join("engine")].into_iter().find(|c| c.join(MARKER).file_on_disk())
    })
}

/// `image::open`, which reads the disk itself, through the engine's own files (`mc3_assets::fs`).
pub fn open_image(path: impl AsRef<Path>) -> image::ImageResult<image::DynamicImage> {
    #[cfg(not(target_arch = "wasm32"))]
    return image::open(path);
    #[cfg(target_arch = "wasm32")]
    image::load_from_memory(&mc3_assets::fs::read(path)?)
}

/// A `.glb` argument: an existing path is used as given; otherwise a bare name is looked up in `root`.
pub fn resolve_glb(root: Option<&Path>, name: &str) -> String {
    let path = Path::new(name);
    if path.on_disk() {
        return name.to_owned();
    }
    let file = if path.extension().is_some() { name.to_owned() } else { format!("{name}.glb") };
    match root {
        Some(r) if path.parent().map_or(true, |p| p.as_os_str().is_empty()) => r.join(file).to_string_lossy().into_owned(),
        _ => name.to_owned(),
    }
}

/// The tune folder that `mc3de setup` extracts next to the engine data (`<data>/../assets/tune`).
pub fn tune_dir(root: &Path) -> Option<PathBuf> {
    let dir = root.parent()?.join("assets").join("tune");
    dir.dir_on_disk().then_some(dir)
}

/// The collision file that goes with a city scene: `<city>_collision.glb` beside it.
pub fn collision_for(scene: &str) -> Option<String> {
    let path = Path::new(scene);
    let city = path.file_stem()?.to_str()?.split('_').next()?;
    Some(path.with_file_name(format!("{city}_collision.glb")).to_string_lossy().into_owned())
}

/// The collision a load of `scene` uses, given the arguments' `current` one. A city's collision file (a name ending
/// `_collision.glb`, as `collision_for` gives) always follows the scene's city, so a race or garage load in another
/// city never keeps the last city's collision (it was drawn one city and collided with another). Any other file
/// (an explicit `--collision`) stays. With none set, a load with a car takes the scene's.
pub fn collision_for_load(scene: &str, current: Option<&str>, has_car: bool) -> Option<String> {
    match current {
        Some(c) if !c.to_ascii_lowercase().ends_with("_collision.glb") => Some(c.to_string()),
        Some(_) => collision_for(scene),
        None if has_car => collision_for(scene),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_load_in_another_city_takes_its_collision() {
        let tokyo = Path::new("d").join("tokyo_collision.glb").to_string_lossy().into_owned();
        let atlanta = Path::new("d").join("atlanta_collision.glb").to_string_lossy().into_owned();
        assert_eq!(collision_for_load("d/tokyo_dusk_clear.glb", Some(&atlanta), true), Some(tokyo.clone()));
        assert_eq!(collision_for_load("d/tokyo_dusk_clear.glb", None, true), Some(tokyo));
        assert_eq!(collision_for_load("d/tokyo_dusk_clear.glb", None, false), None);
        assert_eq!(collision_for_load("d/tokyo_dusk_clear.glb", Some("my/test_ground.glb"), true).as_deref(), Some("my/test_ground.glb"));
    }

    #[test]
    fn short_names_resolve_inside_the_data_folder() {
        let root = Path::new("data");
        assert_eq!(resolve_glb(Some(root), "atlanta_midnight_clear"), Path::new("data").join("atlanta_midnight_clear.glb").to_string_lossy());
        assert_eq!(resolve_glb(Some(root), "sub/x.glb"), "sub/x.glb");
        assert_eq!(resolve_glb(None, "x"), "x");
        assert_eq!(collision_for("d/atlanta_dawn_clear.glb").unwrap(), Path::new("d").join("atlanta_collision.glb").to_string_lossy());
    }
}

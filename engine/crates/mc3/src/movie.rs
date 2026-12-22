//! Movie playback (K-04 / R-25): the `.mjv` frame files and `.wav` soundtracks written by `mc3de movies
//! --engine` from the disc's PSS movies (docs/formats/movies.md). The PS2 shows the 512 × 448 picture on a 4:3
//! screen, so frames are drawn 4:3, centred on black. The video clock is the wall clock from the first frame;
//! the soundtrack starts with it.

use mc3_assets::fs::OnDisk as _;
use anyhow::{Context, Result, bail};
use mc3_render::ui::{Sprite, UiTexture};
use mc3_assets::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// A `.mjv` file: header and frame offsets; frames are read on demand.
pub struct MovieFile {
    file: File,
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    offsets: Vec<u64>,
}

impl MovieFile {
    pub fn open(path: &Path) -> Result<MovieFile> {
        let mut file = File::open(mc3_assets::overlay::resolve(path)).with_context(|| format!("opening {}", path.display()))?;
        let mut head = [0u8; 24];
        file.read_exact(&mut head)?;
        if &head[..4] != b"MJV1" {
            bail!("{} is not an .mjv file", path.display());
        }
        let u = |o: usize| u32::from_le_bytes(head[o..o + 4].try_into().unwrap());
        let n = u(20) as usize;
        let mut raw = vec![0u8; 8 * (n + 1)];
        file.read_exact(&mut raw)?;
        let offsets = raw.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
        Ok(MovieFile { file, width: u(4), height: u(8), fps_num: u(12).max(1), fps_den: u(16).max(1), offsets })
    }

    pub fn frames(&self) -> usize {
        self.offsets.len() - 1
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 * self.fps_den as f64 / self.fps_num as f64
    }

    /// The frame shown `t` seconds in (None once the movie has ended).
    pub fn frame_at(&self, t: f64) -> Option<usize> {
        let i = (t.max(0.0) * self.fps_num as f64 / self.fps_den as f64) as usize;
        (i < self.frames()).then_some(i)
    }

    /// Decodes frame `i` to RGBA8.
    pub fn decode(&mut self, i: usize) -> Result<Vec<u8>> {
        let (a, b) = (self.offsets[i], self.offsets[i + 1]);
        let mut jpeg = vec![0u8; (b - a) as usize];
        self.file.seek(SeekFrom::Start(a))?;
        self.file.read_exact(&mut jpeg)?;
        let img = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)?.to_rgba8();
        if img.width() != self.width || img.height() != self.height {
            bail!("frame {i} is {}x{}, expected {}x{}", img.width(), img.height(), self.width, self.height);
        }
        Ok(img.into_raw())
    }
}

/// Pad input since the last update: whether the button word changed at all (press or release), and which buttons
/// were newly pressed.
#[derive(Clone, Copy, Debug, Default)]
pub struct SkipInput {
    /// Includes unmapped PC keys and mouse clicks, only used for boot logos.
    pub device_press: bool,
    pub changed: bool,
    pub pressed: u32,
}

pub const START: u32 = 0x800;
pub const CROSS: u32 = 0x40;

/// The two studio logos at the head of the boot movies, by the game's name prefixes.
pub fn boot_logo(name: &str) -> bool {
    ["rockstar", "sdlogo"].iter().any(|prefix| {
        name.get(..prefix.len()).is_some_and(|s| s.eq_ignore_ascii_case(prefix))
    })
}

/// FUN_00364A90's skip test, with a PC override for the two boot logos. `elapsed` is the movie's clock (+0x408, 1/60 s
/// per update). `boot` is the flag at 0x619B07: 1 in the executable's data, cleared only by the front-end screen
/// constructor FUN_00362F10, so it is set for the boot movies.
///
/// PC override: with `boot` set, any new key, click or pad press skips `rockstar` and `sdlogo` at once. The game never
/// skips `rockstar` and skips `sdlogo` on any pad change after 4 s.
///
/// As in the game, `mc3intro` skips on any pad change after 0.5 s, and every other movie on a new start or cross press
/// after 0.5 s (strncmp prefixes of 8 / 6 / 8 characters).
pub fn should_skip(name: &str, boot: bool, elapsed: f32, input: SkipInput) -> bool {
    if boot && boot_logo(name) {
        return input.device_press || input.pressed != 0;
    }
    if !input.changed {
        return false;
    }
    if name.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("mc3intro")) {
        return elapsed > 0.5;
    }
    input.pressed & (START | CROSS) != 0 && elapsed > 0.5
}

/// The 4:3 picture rectangle (x, y, w, h) centred in a `width` × `height` window.
pub fn picture_rect(width: f32, height: f32) -> [f32; 4] {
    let (w, h) = if width * 3.0 > height * 4.0 { (height * 4.0 / 3.0, height) } else { (width, width * 3.0 / 4.0) };
    [(width - w) * 0.5, (height - h) * 0.5, w, h]
}

/// Resolves a movie name (`rockstar`, `story/sgameint`) or path to its `.mjv` and `.wav`.
/// FUN_001A99C0: with the session in Tokyo (+0x00 = 3) a movie whose name starts with `Tutorial` is tried in
/// `TokyoTut` first (`TokyoTut%s` with the name from its '/').
pub fn tokyo_tutorial(name: &str, session_city: i32) -> Option<String> {
    let rest = name.strip_prefix("Tutorial").filter(|_| session_city == 3)?;
    Some(format!("TokyoTut{}", &rest[rest.find('/')?..]))
}

pub fn resolve(name: &str, movies_dir: &Path) -> (PathBuf, PathBuf) {
    let p = Path::new(name);
    let base = if p.extension().is_some() { p.with_extension("") } else if p.is_absolute() || p.on_disk() { p.to_path_buf() } else { movies_dir.join(name.to_lowercase()) };
    (base.with_extension("mjv"), base.with_extension("wav"))
}

/// The loading symbol over the intro movie while it cannot be skipped yet (port-only, docs/formats/loading.md): eight dots in a ring in the lower right corner, the brightest running
/// round once a second.
pub fn spinner(white: UiTexture, clock: f32, w: f32, h: f32) -> Vec<Sprite> {
    let (ring, dot) = (h * 0.026, h * 0.0055);
    let (cx, cy) = (w - h * 0.075, h - h * 0.075);
    let mut out = Vec::new();
    // A dark edge first: the movie may be white behind the symbol.
    for (size, dark) in [(dot * 1.5, true), (dot, false)] {
        for i in 0..8 {
            let a = i as f32 / 8.0 * std::f32::consts::TAU;
            let age = (clock - i as f32 / 8.0).rem_euclid(1.0);
            let alpha = 1.0 - 0.85 * age;
            let (x, y) = (cx + ring * a.sin(), cy - ring * a.cos());
            let color = if dark { [0.0, 0.0, 0.0, alpha * 0.6] } else { [1.0, 1.0, 1.0, alpha] };
            out.push(Sprite::new(white, [x - size, y - size, size * 2.0, size * 2.0], [0.0, 0.0, 1.0, 1.0], color));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokyo_has_its_own_tutorials() {
        assert_eq!(tokyo_tutorial("Tutorial/T180", 3).as_deref(), Some("TokyoTut/T180"));
        assert_eq!(tokyo_tutorial("Tutorial/T180", 0), None);
        assert_eq!(tokyo_tutorial("Story/Sgameint", 3), None);
    }

    #[test]
    fn boot_logo_override_preserves_other_skip_rules() {
        let any = SkipInput { changed: true, ..Default::default() };
        let start = SkipInput { changed: true, pressed: START, ..Default::default() };
        let click = SkipInput { device_press: true, ..Default::default() };
        for logo in ["rockstar", "SDLogo"] {
            assert!(should_skip(logo, true, 0.0, click));
            assert!(should_skip(logo, true, 0.0, start));
            assert!(!should_skip(logo, true, 5.0, any)); // release only
            assert!(!should_skip(logo, true, 5.0, SkipInput::default()));
        }
        assert!(!should_skip("story/sgameint", true, 2.0, click));
        assert!(should_skip("rockstar", false, 1.0, start));
        assert!(!should_skip("sdlogo", true, 3.9, any));
        assert!(should_skip("mc3intro", true, 0.6, any));
        assert!(!should_skip("mc3intro", true, 0.4, any));
        assert!(!should_skip("story/sgameint", true, 2.0, any));
        assert!(should_skip("story/sgameint", true, 2.0, SkipInput { changed: true, pressed: CROSS, ..Default::default() }));
        assert!(!should_skip("t180", false, 0.4, start));
    }

    #[test]
    fn picture_is_4_3_and_centred() {
        assert_eq!(picture_rect(1920.0, 1080.0), [240.0, 0.0, 1440.0, 1080.0]);
        assert_eq!(picture_rect(800.0, 800.0), [0.0, 100.0, 800.0, 600.0]);
    }

    #[test]
    fn frame_timing_follows_the_rate() {
        let dir = std::env::temp_dir().join("mc3_movie_test");
        mc3_assets::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.mjv");
        let mut d = b"MJV1".to_vec();
        for v in [2u32, 2, 30000, 1001, 2] {
            d.extend(v.to_le_bytes());
        }
        for v in [48u64, 48, 48] {
            d.extend(v.to_le_bytes());
        }
        mc3_assets::fs::write(&path, d).unwrap();
        let m = MovieFile::open(&path).unwrap();
        assert_eq!(m.frames(), 2);
        assert_eq!(m.frame_at(0.0), Some(0));
        assert_eq!(m.frame_at(0.034), Some(1));
        assert_eq!(m.frame_at(0.07), None);
    }

    #[test]
    fn decodes_the_exported_rockstar_logo() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/movies/rockstar.mjv");
        let Ok(mut m) = MovieFile::open(&path) else { return };
        assert_eq!((m.width, m.height, m.frames()), (512, 448, 210));
        let rgba = m.decode(90).unwrap();
        // The logo's yellow square fills the centre-left of the frame (x 190, y 160).
        let o = 4 * (160 * 512 + 190);
        let (r, g, b) = (rgba[o], rgba[o + 1], rgba[o + 2]);
        assert!(r > 200 && g > 150 && b < 80, "{r} {g} {b}");
    }
}

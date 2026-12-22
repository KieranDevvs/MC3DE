//! Movie subtitles (K-03, docs/formats/movies.md "Movie subtitles", strings.md "Subtitles"): the subtitle object
//! FUN_0059FCB8, its loader FUN_005A0070 (`tune/subtitle/<name>.csv`), its clock FUN_005A0628 and its draw
//! FUN_005A0410. Each movie has two: `<name>` (font `minidub`, a centred box) and `<name>_h` (`bigstencil`, left,
//! orange); with the subtitles option off the names take `_tut` (FUN_00364758).

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use std::path::Path;

/// The PS2 frame the boxes are placed in (DAT_0070E510 × DAT_0070E514; the PSS movies are the same size).
pub const FRAME: (f32, f32) = (512.0, 448.0);

/// One line record (0x20 bytes from +0x0C): start, end (both with the time correction), the five language texts
/// (English, French, German, Italian, Spanish) and the thought flag.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub start: f32,
    pub end: f32,
    pub text: [String; 5],
    pub thought: bool,
}

/// Which of the movie's two objects (movie +4 / +8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Movie +4: `minidub`, box flags 9 (wrapped, centred).
    Main,
    /// Movie +8, the `_h` file: `bigstencil`, box flags 0xA (wrapped; bit 2 is not read by FUN_002BC8A0: left).
    Heading,
}

/// A subtitle object (FUN_0059FCB8) with its file loaded.
#[derive(Clone, Debug)]
pub struct Subtitles {
    pub kind: Kind,
    /// What the buttons its lines name do on the keyboard (PC-only).
    pub context: crate::prompts::Context,
    pub lines: Vec<Line>,
    /// +0x358 / +0x35C (constructor (0.15, 0.6); the file's `position` row: time and end columns).
    pub position: (f32, f32),
    /// +0x360 / +0x364 (constructor (0.7, 0.2); the `size` row).
    pub size: (f32, f32),
    /// +0x370 / +0x380 (RGBA).
    pub talk: [f32; 4],
    pub thought: [f32; 4],
    /// The line index +0x350 (−1 before the first) and the clock +0x390.
    index: i32,
    clock: f32,
}

/// The language column +0x34C from DAT_00619AF8 (FUN_003643F0's jump table 0x658040): en 0, fr 1, de 2, it 3, es 4.
pub fn column(lang: &str) -> usize {
    match lang {
        "fr" => 1,
        "de" => 2,
        "it" => 3,
        "es" => 4,
        _ => 0,
    }
}

/// The two file names FUN_00364758 loads for a movie: `<name>` and `<name>_h`, or with the subtitles option off
/// (DAT_006E066A = 0) the name without its `.txt` / `.pss` extension plus `_tut`, and that plus `_h`.
pub fn names(movie: &str, subtitles_on: bool) -> [String; 2] {
    let base = if subtitles_on {
        movie.to_string()
    } else {
        let lower = movie.to_ascii_lowercase();
        let stem = if lower.contains(".txt") || lower.contains(".pss") { &movie[..movie.len() - 4] } else { movie };
        format!("{stem}_tut")
    };
    [base.clone(), format!("{base}_h")]
}

/// FUN_0059FB98: up to `n` comma-separated fields of one line; a `"` toggles quoting and is dropped, a field ends at
/// an unquoted `,` or at a line end, and keeps at most 255 bytes.
fn fields(line: &[u8], n: usize) -> Vec<Vec<u8>> {
    let mut out = vec![Vec::new(); n];
    let mut i = 0;
    for (k, field) in out.iter_mut().enumerate() {
        let mut quoted = false;
        while i < line.len() {
            let c = line[i];
            if c == b'\n' || c == b'\r' || (c == b',' && !quoted) {
                break;
            }
            if c == b'"' {
                quoted = !quoted;
            } else if field.len() < 255 {
                field.push(c);
            }
            i += 1;
        }
        if line.get(i) != Some(&b',') || k + 1 == n {
            break;
        }
        i += 1;
    }
    out
}

/// `atof` (FUN_00431B08): the longest leading decimal number, else 0.
fn atof(s: &[u8]) -> f32 {
    let t = String::from_utf8_lossy(s);
    let t = t.trim_start();
    let mut end = 0;
    for k in (1..=t.len()).rev() {
        if t.is_char_boundary(k) && t[..k].parse::<f32>().is_ok() {
            end = k;
            break;
        }
    }
    t[..end].parse().unwrap_or(0.0)
}

impl Subtitles {
    /// The constructor's values (FUN_0059FCB8), with movie +8's orange colours (FUN_003643F0).
    pub fn new(kind: Kind) -> Subtitles {
        let (talk, thought) = match kind {
            Kind::Main => ([1.0; 4], [0.75, 0.9, 0.95, 1.0]),
            Kind::Heading => ([0.95, 0.68, 0.0, 1.0], [0.95, 0.68, 0.0, 1.0]),
        };
        Subtitles { kind, context: Default::default(), lines: Vec::new(), position: (0.15, 0.6), size: (0.7, 0.2), talk, thought, index: -1, clock: 0.0 }
    }

    /// FUN_005A0070 over a file's bytes: a header line, then per line the eight columns. `time correction` adds its
    /// time to every later line, `position` / `size` set the box from the time and end columns, other rows are
    /// lines. A start time with ':' (no shipped file has one) is `hh:mm:ss:ff`, read as mm · 60 + ss.ff; it or its end
    /// not being 11 characters stops the read. The end is then the start's time: the game reads the start's digits
    /// again (0x5A0070 takes both from the start's ':').
    pub fn parse(kind: Kind, data: &[u8]) -> Subtitles {
        let mut s = Subtitles::new(kind);
        let mut correction = 0.0;
        for raw in data.split_inclusive(|&b| b == b'\n').skip(1) {
            let f = fields(raw, 8);
            let (t, e) = match f[0].iter().position(|&b| b == b':') {
                None => (atof(&f[0]), atof(&f[7])),
                Some(_) if f[0].len() != 11 || f[7].len() != 11 => break,
                Some(i) => {
                    let digits = |a: usize, b: usize| String::from_utf8_lossy(f[0].get(i + a..(i + b).min(11)).unwrap_or_default()).into_owned();
                    let t = atof(digits(1, 3).as_bytes()) * 60.0 + atof(format!("{}.{}", digits(4, 6), digits(7, 11)).as_bytes());
                    (t, t)
                }
            };
            match f[1].as_slice() {
                b"time correction" => correction += t,
                b"position" => s.position = (t, e),
                b"size" => s.size = (t, e),
                _ => {
                    let text = std::array::from_fn(|k| f[1 + k].iter().map(|&b| b as char).collect());
                    s.lines.push(Line { start: t + correction, end: e + correction, text, thought: f[6] == b"TRUE" });
                }
            }
        }
        s
    }

    /// Loads `<tune>/subtitle/<name>.csv` (the archive's names are lower case); None when it does not open.
    pub fn load(tune: &Path, name: &str, kind: Kind) -> Option<Subtitles> {
        let path = tune.join("subtitle").join(format!("{}.csv", name.to_ascii_lowercase()));
        let data = mc3_assets::overlay::read(&path).ok()?;
        // The map's two tutorials are about its own screen, the hydraulics' about the wheels.
        use crate::prompts::Context;
        let context = if path.to_string_lossy().contains("tnav") {
            Context::Menu
        } else if path.to_string_lossy().contains("thydrol") {
            Context::Hydraulics
        } else {
            Context::Drive
        };
        Some(Subtitles { context, ..Subtitles::parse(kind, &data) })
    }

    /// FUN_005A0628: the clock advances by dt; when the next line's start has come the index steps to it (one step
    /// per update; the unused records' starts are 100000).
    pub fn update(&mut self, dt: f32) {
        self.clock += dt;
        let next = (self.index + 1) as usize;
        if self.lines.get(next).is_some_and(|l| l.start <= self.clock) {
            self.index += 1;
        }
    }

    /// FUN_005A0410's test and text: the current line while the clock has not passed its end, with its colour.
    pub fn current(&self, column: usize) -> Option<(&str, [f32; 4])> {
        let l = self.lines.get(usize::try_from(self.index).ok()?)?;
        (self.clock <= l.end).then(|| (l.text[column.min(4)].as_str(), if l.thought { self.thought } else { self.talk }))
    }

    /// FUN_0059FF88's box in frame pixels for a movie of `movie` size: (left, top, right, bottom), each truncated.
    pub fn bounds(&self, movie: (f32, f32)) -> (f32, f32, f32, f32) {
        let w = if movie.0 == 0.0 { FRAME.0 } else { movie.0.min(FRAME.0) };
        let h = if movie.1 == 0.0 { FRAME.1 } else { movie.1.min(FRAME.1) };
        let (ox, oy) = ((FRAME.0 - w) * 0.5, (FRAME.1 - h) * 0.5);
        let t = |v: f32| (v as i32) as f32;
        (t(ox + self.position.0 * w), t(oy + self.position.1 * h), t(ox + (self.position.0 + self.size.0) * w), t(oy + (self.position.1 + self.size.1) * h))
    }
}

/// The box colour FUN_005A0410 writes (+0x38): each channel × 255 truncated, alpha halved for the GS
/// ((a · 255 + 1) >> 1); returned as the UI layer's 0..1 colour (0x80 alpha = 1).
pub fn gs_color(c: [f32; 4]) -> [f32; 4] {
    let b = |v: f32| ((v * 255.0) as i32) as f32 / 255.0;
    [b(c[0]), b(c[1]), b(c[2]), ((((c[3] * 255.0) as i32 + 1) >> 1) as f32 / 128.0).min(1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_subtitles_option() {
        assert_eq!(names("Story/Sgameint", true), ["Story/Sgameint", "Story/Sgameint_h"]);
        assert_eq!(names("Tutorial/T180", false), ["Tutorial/T180_tut", "Tutorial/T180_tut_h"]);
        assert_eq!(names("Tutorial/T180.pss", false), ["Tutorial/T180_tut", "Tutorial/T180_tut_h"]);
    }

    #[test]
    fn language_columns_follow_the_jump_table() {
        assert_eq!(["en", "fr", "de", "it", "es"].map(column), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn fields_drop_quotes_and_keep_quoted_commas() {
        let f = fields(b"9.5,\"a, b\",\"\"x\"\",,,,FALSE,15\r\n", 8);
        assert_eq!(f[1], b"a, b");
        assert_eq!(f[2], b"x");
        assert_eq!(f[6], b"FALSE");
        assert_eq!(f[7], b"15");
    }

    #[test]
    fn parse_applies_the_control_rows() {
        let csv = b"Time Code,English,French,German,Italian,Spanish,thought,end time\n0,time correction,,,,,,\n0.085,position,,,,,,0.8\n0.85,size,,,,,,0.15\n2,time correction,,,,,,\n9.5,Hi,Salut,Hallo,Ciao,Hola,TRUE,15\n";
        let s = Subtitles::parse(Kind::Main, csv);
        assert_eq!((s.position, s.size), ((0.085, 0.8), (0.85, 0.15)));
        assert_eq!(s.lines.len(), 1);
        assert_eq!((s.lines[0].start, s.lines[0].end, s.lines[0].thought), (11.5, 17.0, true));
        assert_eq!(s.lines[0].text[4], "Hola");
    }

    /// The `hh:mm:ss:ff` times: minutes and seconds count, the end repeats the start, another length ends the file.
    #[test]
    fn parse_reads_minutes() {
        let csv = b"h\n00:01:02:50,A,,,,,FALSE,00:01:09:00\n70,B,,,,,FALSE,71\n1:02,C,,,,,FALSE,1:03\n80,D,,,,,FALSE,81\n";
        let s = Subtitles::parse(Kind::Main, csv);
        assert_eq!(s.lines.iter().map(|l| (l.start, l.end)).collect::<Vec<_>>(), [(62.5, 62.5), (70.0, 71.0)]);
    }

    #[test]
    fn clock_steps_one_line_per_update_and_hides_after_the_end() {
        let csv = b"h\n1,A,,,,,FALSE,2\n1.5,B,,,,,FALSE,3\n";
        let mut s = Subtitles::parse(Kind::Main, csv);
        assert!(s.current(0).is_none());
        s.update(1.6);
        assert_eq!(s.current(0).unwrap().0, "A");
        s.update(0.0);
        assert_eq!(s.current(0).unwrap().0, "B");
        s.update(1.5);
        assert!(s.current(0).is_none());
    }

    #[test]
    fn box_spans_the_frame_fractions() {
        let mut s = Subtitles::new(Kind::Main);
        (s.position, s.size) = ((0.085, 0.8), (0.85, 0.15));
        assert_eq!(s.bounds((512.0, 448.0)), (43.0, 358.0, 478.0, 425.0));
        assert_eq!(gs_color([1.0; 4]), [1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn pal_story_and_forced_tutorial_tracks_have_five_language_columns() {
        let tune = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        if !tune.join("subtitle").dir_on_disk() { return; }
        for (movie, enabled) in [("Story/Sgameint", true), ("Tutorial/T180", false)] {
            let mut track = Subtitles::load(&tune, &names(movie, enabled)[0], Kind::Main).unwrap();
            track.update(track.lines[0].start + 0.01);
            let mut texts = std::collections::HashSet::new();
            for lang in ["en", "fr", "de", "it", "es"] {
                let (text, _) = track.current(column(lang)).unwrap();
                assert!(!text.trim().is_empty(), "{movie} {lang}");
                texts.insert(text);
            }
            assert_eq!(texts.len(), 5, "{movie}");
        }
    }

    #[test]
    fn shipped_story_file_parses() {
        let tune = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        let Some(s) = Subtitles::load(&tune, "Story/Sgameint", Kind::Main) else { return };
        assert_eq!((s.position, s.size), ((0.085, 0.8), (0.85, 0.15)));
        assert_eq!(s.lines[0].start, 2.5);
        assert!(s.lines[0].text[0].starts_with("...hey, I just hooked your ride up"));
    }
}

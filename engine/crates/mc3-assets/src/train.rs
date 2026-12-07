//! Trains: `tune/city/<city>.traintype` (FUN_002323E0) and `tune/city/<city>.train` (FUN_0022F020).
//! See docs/formats/trains.md.
//!
//! Both are token files: whitespace-separated words, `"quoted"` strings. The readers expect each keyword in a
//! fixed order; optional segment fields are taken only when the next token matches (FUN_00434160), in the order
//! listed in [`TrainSegment`].

use anyhow::{Context, Result, bail};
use glam::Vec3;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct TrainSegment {
    /// `ModelType "name"`: one of the city's train types (a vehicle, `vehicle/<name>`).
    pub model: String,
    /// `Audio "name"`
    pub audio: Option<String>,
    /// `AudioInnerRadius f`
    pub audio_inner_radius: Option<f32>,
    /// `AudioOuterRadius f`
    pub audio_outer_radius: Option<f32>,
    /// `HornAudio "name"`
    pub horn_audio: Option<String>,
    /// `HornAudioInnerRadius f`
    pub horn_inner_radius: Option<f32>,
    /// `HornAudioOuterRadius f`
    pub horn_outer_radius: Option<f32>,
    /// `ReverseDraw` (segment +0x70): the model is drawn turned 180 degrees.
    pub reverse_draw: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrainDef {
    /// `TrackNumber n`: index into the tracks built from the road graph.
    pub track: usize,
    pub segments: Vec<TrainSegment>,
    /// `Properties { Position x y z }`: where the train is placed (nearest track point).
    pub position: Vec3,
    /// `Properties { Speed f }`: top speed in m/s (default 20, FUN_00233218).
    pub speed: f32,
}

struct Tokens<'a> {
    words: Vec<&'a str>,
    pos: usize,
}

impl<'a> Tokens<'a> {
    fn new(text: &'a str) -> Self {
        Tokens { words: text.split_whitespace().collect(), pos: 0 }
    }
    fn next(&mut self) -> Result<&'a str> {
        let w = self.words.get(self.pos).copied().context("unexpected end of file")?;
        self.pos += 1;
        Ok(w)
    }
    fn expect(&mut self, word: &str) -> Result<()> {
        let w = self.next()?;
        if w != word {
            bail!("expected {word}, found {w}");
        }
        Ok(())
    }
    /// Takes the next token if it is `word` (FUN_00434160).
    fn optional(&mut self, word: &str) -> bool {
        let hit = self.words.get(self.pos) == Some(&word);
        if hit {
            self.pos += 1;
        }
        hit
    }
    fn string(&mut self) -> Result<String> {
        Ok(self.next()?.trim_matches('"').to_owned())
    }
    fn int(&mut self) -> Result<i64> {
        let w = self.next()?;
        w.parse().with_context(|| format!("bad integer {w}"))
    }
    /// atof-style: the longest numeric prefix ("30.0f" reads as 30).
    fn float(&mut self) -> Result<f32> {
        let w = self.next()?;
        let end = w
            .char_indices()
            .take_while(|&(i, c)| c.is_ascii_digit() || c == '.' || ((c == '-' || c == '+') && i == 0) || c == 'e' || c == 'E')
            .map(|(i, c)| i + c.len_utf8())
            .last()
            .unwrap_or(0);
        w[..end].parse().with_context(|| format!("bad float {w}"))
    }
}

/// `.traintype`: `NumTrainTypes n`, then n × `TrainType { "name" }`.
pub fn parse_train_types(text: &str) -> Result<Vec<String>> {
    let mut t = Tokens::new(text);
    t.expect("NumTrainTypes")?;
    let n = t.int()?;
    (0..n)
        .map(|_| {
            t.expect("TrainType")?;
            t.expect("{")?;
            let name = t.string()?;
            t.expect("}")?;
            Ok(name)
        })
        .collect()
}

/// `.train`: `NumTrains n`, then n × `Train { NumTrainSegments n TrackNumber t TrainSegment {..}×n
/// Properties { Position x y z Speed f } }`.
pub fn parse_trains(text: &str) -> Result<Vec<TrainDef>> {
    let mut t = Tokens::new(text);
    t.expect("NumTrains")?;
    let n = t.int()?;
    let mut trains = Vec::new();
    for _ in 0..n {
        t.expect("Train")?;
        t.expect("{")?;
        t.expect("NumTrainSegments")?;
        let count = t.int()?;
        t.expect("TrackNumber")?;
        let track = t.int()?.max(0) as usize;
        let mut segments = Vec::new();
        for _ in 0..count {
            t.expect("TrainSegment")?;
            t.expect("{")?;
            t.expect("ModelType")?;
            let model = t.string()?;
            let audio = if t.optional("Audio") { Some(t.string()?) } else { None };
            let audio_inner_radius = if t.optional("AudioInnerRadius") { Some(t.float()?) } else { None };
            let audio_outer_radius = if t.optional("AudioOuterRadius") { Some(t.float()?) } else { None };
            let horn_audio = if t.optional("HornAudio") { Some(t.string()?) } else { None };
            let horn_inner_radius = if t.optional("HornAudioInnerRadius") { Some(t.float()?) } else { None };
            let horn_outer_radius = if t.optional("HornAudioOuterRadius") { Some(t.float()?) } else { None };
            let reverse_draw = t.optional("ReverseDraw");
            t.expect("}")?;
            segments.push(TrainSegment { model, audio, audio_inner_radius, audio_outer_radius, horn_audio, horn_inner_radius, horn_outer_radius, reverse_draw });
        }
        t.expect("Properties")?;
        t.expect("{")?;
        t.expect("Position")?;
        let position = Vec3::new(t.float()?, t.float()?, t.float()?);
        t.expect("Speed")?;
        let speed = t.float()?;
        t.expect("}")?;
        t.expect("}")?;
        trains.push(TrainDef { track, segments, position, speed });
    }
    Ok(trains)
}

pub fn load_trains(path: impl AsRef<Path>) -> Result<Vec<TrainDef>> {
    let path = path.as_ref();
    parse_trains(&crate::overlay::read_to_string(path).with_context(|| format!("reading {}", path.display()))?)
        .with_context(|| format!("parsing {}", path.display()))
}

/// The min and max corners of a `.bnd` bound: a `type: box` bound's `centroid` ± `size` / 2, otherwise its
/// vertices (`v x y z` lines). The train code uses the bound's box (the vehicle's `bound` object, FUN_0022FC50)
/// for each car's half-length.
pub fn bound_box(text: &str) -> Option<(Vec3, Vec3)> {
    let field = |name: &str| -> Option<Vec3> {
        let line = text.lines().find(|l| l.trim_start().starts_with(name))?;
        let v: Vec<f32> = line.trim_start()[name.len()..].split_whitespace().filter_map(|x| x.parse().ok()).collect();
        (v.len() == 3).then(|| Vec3::new(v[0], v[1], v[2]))
    };
    if text.lines().any(|l| l.split_whitespace().collect::<Vec<_>>() == ["type:", "box"]) {
        let (size, centre) = (field("size:")?, field("centroid:")?);
        return Some((centre - size * 0.5, centre + size * 0.5));
    }
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    let mut any = false;
    for line in text.lines() {
        let mut w = line.split_whitespace();
        if w.next() != Some("v") {
            continue;
        }
        let v: Vec<f32> = w.take(3).filter_map(|x| x.parse().ok()).collect();
        if v.len() == 3 {
            let p = Vec3::new(v[0], v[1], v[2]);
            lo = lo.min(p);
            hi = hi.max(p);
            any = true;
        }
    }
    any.then_some((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRAIN: &str = "NumTrains 1\n\nTrain\n{\n\tNumTrainSegments 2\n\tTrackNumber\t1\n\tTrainSegment\n\t{\n\t\tModelType \"va_train_detroit\"\n\t\tAudio \"TRAIN\" \n\t\tAudioInnerRadius 20.0000\n\t\tAudioOuterRadius 110.0000\n\t\tHornAudio \"TRAIN_HORN\"\n\t\tHornAudioInnerRadius 20.0000\n\t\tHornAudioOuterRadius 110.0000\n\t\tReverseDraw\n\t}\n\tTrainSegment\n\t{\n\t\tModelType \"va_train_detroit\"\n\t}\n\t\n\tProperties\n\t{\n\t\tPosition  501.4 7.1 344.3\n\t\tSpeed\t30.0f\n\t}\n}\n";

    #[test]
    fn parses_trains() {
        let trains = parse_trains(TRAIN).unwrap();
        assert_eq!(trains.len(), 1);
        let t = &trains[0];
        assert_eq!(t.track, 1);
        assert_eq!(t.speed, 30.0);
        assert_eq!(t.position, Vec3::new(501.4, 7.1, 344.3));
        assert_eq!(t.segments.len(), 2);
        assert!(t.segments[0].reverse_draw && !t.segments[1].reverse_draw);
        assert_eq!(t.segments[0].horn_audio.as_deref(), Some("TRAIN_HORN"));
        assert_eq!(t.segments[1].audio, None);
    }

    #[test]
    fn parses_types_and_bounds() {
        assert_eq!(parse_train_types("NumTrainTypes 1\n\nTrainType\n{\n\t\"va_train_tokyo\"\n}\n").unwrap(), vec!["va_train_tokyo"]);
        let (lo, hi) = bound_box("verts: 2\nv -1.7 -0.5 0.0 \nv 1.7 3.7 -13.0 \n").unwrap();
        assert_eq!((lo.z, hi.z), (-13.0, 0.0));
        let (lo, hi) = bound_box("version: 1.10
type: box

size: 3 4 10
centroid: 0 1.6 -5
").unwrap();
        assert_eq!((lo.z, hi.z), (-10.0, 0.0));
    }
}

//! The city walla (W-06, audio.md "City walla"): the ambience streams that play on the music's stream slot while the
//! radio is off. The object (FUN_001BC4E0, 0x44 bytes, audio events object +8) is built at the level state's enter
//! FUN_001A8E70 and updated each frame by FUN_001BD108 (from FUN_001A4360).

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use crate::audio_mix::{MixCurve, Piece};
use crate::sound::{GameRand, Playlist};
use glam::Vec3;
use std::path::Path;

/// FUN_002580B0's rectangles by session city (0 `sd`, 1 `atlanta`, 2 `detroit`): (min, max); others take the city
/// root's +0x238 / +0x244.
pub const CITY_BOUNDS: [([f32; 3], [f32; 3]); 3] = [
    ([-1160.0, -57.220211, -1240.0], [1680.0, 184.172424, 1800.0]),
    ([-1360.0, -23.035089, -1360.0], [1080.0, 272.697723, 1160.0]),
    ([-1800.0, -16.075577, -1400.0], [1480.0, 302.399750, 1720.0]),
];

/// `tune/audio/city/<city>.walladata` (FUN_001BD748): u32 width +0x04, u32 height +0x08, a u32 not kept, then
/// width × height cell bytes (+0x14), each a colour index.
#[derive(Clone, Debug, Default)]
pub struct WallaMap {
    pub width: i32,
    pub height: i32,
    pub cells: Vec<u8>,
}

impl WallaMap {
    pub fn parse(b: &[u8]) -> Option<WallaMap> {
        let u = |o: usize| b.get(o..o + 4).map(|s| i32::from_le_bytes(s.try_into().unwrap()));
        let (width, height) = (u(0)?, u(4)?);
        let n = usize::try_from(width).ok()? * usize::try_from(height).ok()?;
        let cells = b.get(12..12 + n)?.to_vec();
        Some(WallaMap { width, height, cells })
    }

    /// FUN_001BD660(map, &out, uvw): the byte at (int)(w · height) · width + (int)(u · width). The game does not test
    /// the range, so past a row's end it reads the next row, as here. Only San Diego's sea bed (z −1562) lies before the
    /// map; the game reads whatever is in memory there, the port nothing (colour 0).
    pub fn cell(&self, u: f32, w: f32) -> Option<u8> {
        let i = (w * self.height as f32) as i32 as i64 * self.width as i64 + (u * self.width as f32) as i32 as i64;
        usize::try_from(i).ok().and_then(|i| self.cells.get(i)).copied()
    }
}

/// `<city>.colors` (FUN_001BD818): `Version`, `ColorTable { NumColors n RGB r g b … }`.
pub fn parse_colors(text: &str) -> Vec<[u8; 3]> {
    let t: Vec<&str> = text.split_whitespace().collect();
    let n: usize = t.iter().position(|k| *k == "NumColors").and_then(|i| t.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() && out.len() < n {
        if t[i] == "RGB" {
            let c = |k: usize| t.get(i + k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as u8;
            out.push([c(1), c(2), c(3)]);
            i += 4;
        } else {
            i += 1;
        }
    }
    out
}

/// `<city>.citywallatune` (FUN_001BD9A0, class `cityWallaTune`): `StartSpeed` +0x0C, `EndSpeed` +0x10 (mph; the
/// constructor FUN_001BD580 sets 20 / 80) and the `FadeOutCurve` (+0x1C, a FUN_00204D28 curve).
#[derive(Clone, Debug)]
pub struct WallaTune {
    pub start_speed: f32,
    pub end_speed: f32,
    pub fade_out: MixCurve,
}

impl Default for WallaTune {
    fn default() -> Self {
        WallaTune { start_speed: 20.0, end_speed: 80.0, fade_out: MixCurve::default() }
    }
}

impl WallaTune {
    pub fn parse(text: &str) -> WallaTune {
        let t: Vec<&str> = text.split_whitespace().collect();
        let mut out = WallaTune::default();
        let num = |k: &str| t.iter().position(|w| *w == k).and_then(|i| t.get(i + 1)).and_then(|v| v.parse::<f32>().ok());
        if let Some(v) = num("StartSpeed") {
            out.start_speed = v;
        }
        if let Some(v) = num("EndSpeed") {
            out.end_speed = v;
        }
        if let Some(i) = t.iter().position(|w| *w == "FadeOutCurve") {
            let text = t[i + 1..].join(" ");
            out.fade_out = crate::audio_mix::parse_curves(&format!("NumCurves 1 Curve {text}")).pop().unwrap_or_default();
        }
        out
    }
}

/// FUN_00204A20 → FUN_00204BE8: the first piece (FUN_00204AA8) ending at or after x, else 1.0.
pub fn curve_value(c: &MixCurve, x: f32) -> f32 {
    c.pieces.iter().find(|p: &&Piece| x <= p.end_x).map_or(1.0, |p| p.a * x * x + p.b * x + p.c)
}

/// The list name (FUN_001BC4E0's formats 0x63BCCB..0x63BEFE): `city/<city>/walla/<city>_<r>_<g>_<b>` (three
/// digits each), then `m` at midnight (session +4 = 1) else `d`, `i` for the second list, `_rain` when rainy (+8 =
/// 2) and `_nt` without traffic (+0x10B clear).
pub fn list_name(city: &str, rgb: [u8; 3], midnight: bool, inside: bool, rainy: bool, traffic: bool) -> String {
    format!(
        "city/{city}/walla/{city}_{:03}_{:03}_{:03}{}{}{}{}",
        rgb[0],
        rgb[1],
        rgb[2],
        if midnight { "m" } else { "d" },
        if inside { "i" } else { "" },
        if rainy { "_rain" } else { "" },
        if traffic { "" } else { "_nt" }
    )
}

/// What the update asks of the stream slot (sound manager channel 2 on slot +8, the music's).
#[derive(Clone, Debug, PartialEq)]
pub enum SlotCall {
    /// FUN_002058B0(0, mgr, 2, song): the slot takes the song unless it is the slot's current (+0x18) or pending
    /// (+0x1C) one.
    Start(String),
    /// FUN_00205678(mgr, 2, song): the song the stream chains to when the playing one ends (+0x20 → the handle's
    /// vt+0x58, AUDVAG command 0x2014).
    Queue(String),
}

/// The slot's state the update reads: FUN_00205CD0(mgr, 2) (the slot's owner is 2 and its stream plays) and
/// FUN_00205C50(mgr, 2) (owner 2 and the voice was started and has not ended, vt+0x50 FUN_005CCE70).
#[derive(Clone, Copy, Debug, Default)]
pub struct SlotState {
    pub playing: bool,
    pub busy: bool,
}

/// One frame's result: the global SCREAM register 7's value (vt+0x2C(7, v) on DAT_0061934C +0x380), the slot calls
/// and the slot's volume (FUN_00205D50).
#[derive(Clone, Debug, Default)]
pub struct WallaFrame {
    pub register: i8,
    pub calls: Vec<SlotCall>,
    pub volume: f32,
}

/// The player the update follows (FUN_001BD4C8: offline, player 0): its car's position, speed and whether its tyre
/// object's SndFx (audWheel +0x68, FUN_002D1C48) is set. A player without a car (the front end) is at its camera
/// (FUN_0051B808), heard only near `point`.
#[derive(Clone, Copy, Debug)]
pub struct WallaPlayer {
    pub position: Vec3,
    pub speed: f32,
    pub inside: bool,
    /// Without a car: +0x20 (FUN_001A4458, the menu camera's target eye).
    pub point: Option<Vec3>,
}

#[derive(Clone, Debug)]
pub struct CityWalla {
    pub map: WallaMap,
    pub tune: WallaTune,
    /// +0x08 / +0x10 (|min x|, |min z|) and +0x14 / +0x1C (|max x| + |min x|, |max z| + |min z|).
    pub offset: (f32, f32),
    pub size: (f32, f32),
    /// +0x34 / +0x3C: a list per colour, outside and `i` (each None when its file does not load).
    pub lists: Vec<Option<Playlist>>,
    pub inside: Vec<Option<Playlist>>,
    /// +0x00: the colour index playing, −1 after a reset.
    pub current: i32,
}

impl CityWalla {
    /// FUN_001BC4E0. `tune` is `tune/audio`; `city` the city table's name; `bounds` FUN_002580B0's (min, max).
    /// Ends with the register-7 record's start (vt+0x10 on DAT_0061934C +0x380): one shared `rand()` draw, the
    /// value `rand() % 100 + 1` (returned for the sound manager).
    pub fn load(tune: &Path, city: &str, bounds: ([f32; 3], [f32; 3]), midnight: bool, rainy: bool, traffic: bool, rand: &mut GameRand) -> (CityWalla, i8) {
        let dir = tune.join("city");
        let map = mc3_assets::overlay::read(dir.join(format!("{city}.walladata"))).ok().and_then(|b| WallaMap::parse(&b)).unwrap_or_default();
        let colors = mc3_assets::overlay::read_to_string(dir.join(format!("{city}.colors"))).map(|t| parse_colors(&t)).unwrap_or_default();
        let tune_data = mc3_assets::overlay::read_to_string(dir.join(format!("{city}.citywallatune"))).map(|t| WallaTune::parse(&t)).unwrap_or_default();
        let list = |rgb: [u8; 3], inside: bool| {
            let name = list_name(city, rgb, midnight, inside, rainy, traffic);
            let mut path = tune.join("playlist");
            for p in name.split('/') {
                path.push(p);
            }
            path.set_extension("play");
            mc3_assets::overlay::read_to_string(&path).ok().map(|t| Playlist::parse(&t))
        };
        let lists = colors.iter().map(|&c| list(c, false)).collect();
        let inside = colors.iter().map(|&c| list(c, true)).collect();
        let (min, max) = bounds;
        let (ox, oz) = (min[0].abs(), min[2].abs());
        let walla = CityWalla { map, tune: tune_data, offset: (ox, oz), size: (max[0].abs() + ox, max[2].abs() + oz), lists, inside, current: -1 };
        log::info!(
            "walla: {city}, {} x {} cells, {} colours, {} lists",
            walla.map.width,
            walla.map.height,
            walla.lists.len(),
            walla.lists.iter().chain(&walla.inside).filter(|l| l.is_some()).count()
        );
        (walla, (rand.next() % 100 + 1) as i8)
    }

    /// FUN_001BCF78 with a car: 1 up to `StartSpeed`, 0 past `EndSpeed` (mph · 0.44704), the fade-out curve between.
    pub fn volume(&self, speed: f32) -> f32 {
        let start = self.tune.start_speed * 0.44704;
        let end = self.tune.end_speed * 0.44704;
        if speed <= end {
            if speed <= start {
                return 1.0;
            }
            return curve_value(&self.tune.fade_out, (speed - start) / (end - start));
        }
        0.0
    }

    /// FUN_001BCDE8 (the session reset FUN_001A43E8): register 7 = 0 and the slot's channel 2 stopped
    /// (FUN_001BCE30), then +0x20 = 0, the colour −1, +0x24 / +0x28 = 0.
    pub fn reset(&mut self) {
        self.current = -1;
    }

    /// FUN_001BD108, once the caller has passed its gate (FUN_00208090: the music is off (sound manager +0x71) or its
    /// option is at most 0.005, and the SFX option is at least 0.005; the manager's +0x72 / +0x75 clear).
    pub fn update(&mut self, player: Option<WallaPlayer>, slot: SlotState, rand: &mut GameRand) -> WallaFrame {
        let mut index = 0i32;
        let mut volume = 1.0;
        let mut inside = false;
        if let Some(p) = player {
            inside = p.inside;
            // FUN_001BCF78: without a car 1 within 100 of the point on every axis, else 0.
            volume = match p.point {
                Some(at) => (p.position - at).abs().cmple(Vec3::splat(100.0)).all() as i32 as f32,
                None => self.volume(p.speed),
            };
            let u = (p.position.x + self.offset.0) / self.size.0;
            let w = (p.position.z + self.offset.1) / self.size.1;
            if let Some(c) = self.map.cell(u, w) {
                index = c as i32;
            }
        }
        let register = (rand.next() % 100 + 1) as i8;
        let mut calls = Vec::new();
        let lists = if inside { &mut self.inside } else { &mut self.lists };
        if index < lists.len() as i32 {
            let list = lists[index as usize].as_mut();
            let mut pick = |l: &mut Playlist| l.pick(rand).map(|i| l.songs[i].clone());
            if index == self.current {
                if let Some(l) = list {
                    if !slot.playing {
                        if volume != 0.0 && !slot.busy {
                            if let Some(a) = pick(l) {
                                calls.push(SlotCall::Start(a));
                                if let Some(b) = pick(l) {
                                    calls.push(SlotCall::Queue(b));
                                }
                            }
                        }
                    } else if let Some(a) = pick(l) {
                        calls.push(SlotCall::Queue(a));
                    }
                }
            } else {
                self.current = index;
                if let Some(l) = list
                    && let Some(a) = pick(l)
                {
                    if !slot.busy {
                        if volume != 0.0 {
                            calls.push(SlotCall::Start(a));
                            if let Some(b) = pick(l) {
                                calls.push(SlotCall::Queue(b));
                            }
                        }
                    } else {
                        calls.push(SlotCall::Queue(a));
                    }
                }
            }
        }
        WallaFrame { register, calls, volume }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(n: usize) -> Playlist {
        let mut t = format!("num_songs: {n}\n");
        for k in 0..n {
            t.push_str(&format!("ambiences/A_{k}\n"));
        }
        Playlist::parse(&t)
    }

    /// The shipped `sd.citywallatune` (all four cities' are the same).
    const SD_TUNE: &str = "type: a\ncityWalla {\n  StartSpeed 30.000\n  EndSpeed 80.000\n  FadeOutCurve {\n    MinX 0.000000 \n    MaxX 1.000000 \n    MinY 0.000000 \n    MaxY 1.000000 \n    Series0 {\n      X0 0.0 \n      Y0 1.0 \n      X1 0.27 \n      Y1 0.75 \n      X2 0.5 \n      Y2 0.4 \n    }\n    Series1 {\n      X0 0.5 \n      Y0 0.4 \n      X1 0.75 \n      Y1 0.1 \n      X2 1.0 \n      Y2 0.0 \n    }\n  }\n}";

    fn walla() -> CityWalla {
        let map = WallaMap { width: 2, height: 2, cells: vec![0, 1, 2, 1] };
        CityWalla {
            map,
            tune: WallaTune::parse(SD_TUNE),
            offset: (100.0, 100.0),
            size: (200.0, 200.0),
            lists: vec![Some(list(2)), Some(list(2)), None],
            inside: vec![Some(list(2)), None, None],
            current: -1,
        }
    }

    #[test]
    fn names_follow_the_formats() {
        assert_eq!(list_name("sd", [0, 174, 110], false, false, false, true), "city/sd/walla/sd_000_174_110d");
        assert_eq!(list_name("sd", [1, 2, 3], true, true, true, false), "city/sd/walla/sd_001_002_003mi_rain_nt");
    }

    #[test]
    fn the_fade_follows_speed() {
        let w = walla();
        assert_eq!(w.volume(0.0), 1.0);
        assert_eq!(w.volume(30.0 * 0.44704), 1.0);
        assert_eq!(w.volume(81.0 * 0.44704), 0.0);
        // Half way (55 mph): the second piece at x = 0.5 is 0.4.
        assert!((w.volume(55.0 * 0.44704) - 0.4).abs() < 1e-4);
    }

    #[test]
    fn a_new_cell_starts_and_queues_then_queues_each_frame() {
        let mut w = walla();
        let mut r = GameRand::new(1);
        let p = WallaPlayer { position: Vec3::new(50.0, 0.0, -50.0), speed: 0.0, inside: false, point: None };
        // u = 0.75, w = 0.25: cell (row 0, column 1) = colour 1.
        let f = w.update(Some(p), SlotState::default(), &mut r);
        assert_eq!(w.current, 1);
        assert_eq!(f.calls, vec![SlotCall::Start("ambiences/A_1".into()), SlotCall::Queue("ambiences/A_0".into())]);
        let f = w.update(Some(p), SlotState { playing: true, busy: true }, &mut r);
        assert_eq!(f.calls, vec![SlotCall::Queue("ambiences/A_1".into())]);
        // Inside (a SndFx surface) the `i` list of colour 1 is missing: nothing.
        let f = w.update(Some(WallaPlayer { inside: true, ..p }), SlotState::default(), &mut r);
        assert!(f.calls.is_empty());
        // A colour without a list keeps the walla silent.
        let f = w.update(Some(WallaPlayer { position: Vec3::new(-50.0, 0.0, 50.0), ..p }), SlotState::default(), &mut r);
        assert_eq!(w.current, 2);
        assert!(f.calls.is_empty());
        assert!((1..=100).contains(&f.register));
    }

    /// PCSX2, title screen with the Music option at 0: no stream while the camera flew in from over 100 m away, then one.
    #[test]
    fn in_the_menus_it_starts_once_the_camera_is_near_its_target() {
        let mut w = walla();
        let mut r = GameRand::new(1);
        let far = WallaPlayer { position: Vec3::new(-70.0, 0.0, -50.0), speed: 0.0, inside: false, point: Some(Vec3::new(50.0, 0.0, -50.0)) };
        let f = w.update(Some(far), SlotState::default(), &mut r);
        assert!(f.calls.is_empty() && f.volume == 0.0);
        let f = w.update(Some(WallaPlayer { position: Vec3::new(-49.0, 0.0, -50.0), ..far }), SlotState::default(), &mut r);
        assert!(f.calls.len() == 2 && f.volume == 1.0);
    }

    #[test]
    fn the_shipped_data_loads() {
        let tune = Path::new("../../../out/assets/tune/audio");
        if !tune.dir_on_disk() {
            return;
        }
        let (w, reg) = CityWalla::load(tune, "sd", CITY_BOUNDS[0], true, false, true, &mut GameRand::new(1));
        assert_eq!((w.map.width, w.map.height), (128, 128));
        assert_eq!(w.lists.len(), 19);
        assert!(w.lists.iter().all(|l| l.is_some()));
        assert!((1..=100).contains(&reg));
    }
}

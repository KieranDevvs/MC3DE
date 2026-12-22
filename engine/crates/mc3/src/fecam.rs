//! The front-end city camera (U-03; frontend.md "Front-end city camera"): the front-end wrapper DAT_00617980's
//! camera points (+0x650 look-at, +0x65C eye), its eased move between screens (FUN_003224C8 / FUN_00322618) and the
//! main menu's camera paths (`anim/<c>_<name>.anim`, FUN_003217E0, played by FUN_00322350 / FUN_00322618).

use glam::Vec3;

/// The wrapper's defaults (FUN_003211D0): +0x34, the eased move's seconds, and +0x30, the path's.
pub const MOVE_SECONDS: f32 = 1.0;
pub const PATH_SECONDS: f32 = 1.5;
/// FUN_00322618's path clock step per frame (DAT_00617988 += 0.033), and the front end's frames a second: two vblanks
/// of the PAL disc's 50 Hz (PCSX2: the title's path steps every 40 ms, 3.68 s in all).
pub const PATH_STEP: f32 = 0.033;
pub const FRAME_RATE: f32 = 25.0;

/// The lens of the front end's camera (viewport 0's camera +0x70, FUN_0031F088), read at the title on PCSX2: the root
/// camera's FOV +0x88 and far +0x90 (FUN_0031EC58), but near +0x8C 0.1, not its 0.5.
pub const FOV: f32 = 65.0;
pub const NEAR: f32 = 0.1;
pub const FAR: f32 = 600.0;

/// The eleven paths (FUN_003217E0) in +0x680 order, after the city's letter.
pub const PATHS: [&str; 11] = ["_mtoc", "_mtoa", "_mton", "_mtoo", "_mtos", "_ctom", "_atom", "_ntom", "_otom", "_stom", "_title"];
pub const PATH_MTOC: usize = 0;
pub const PATH_MTOA: usize = 1;
pub const PATH_MTON: usize = 2;
pub const PATH_MTOO: usize = 3;
pub const PATH_MTOS: usize = 4;
pub const PATH_CTOM: usize = 5;
pub const PATH_ATOM: usize = 6;
pub const PATH_NTOM: usize = 7;
pub const PATH_OTOM: usize = 8;
pub const PATH_STOM: usize = 9;
pub const PATH_TITLE: usize = 10;

/// The city records' names (DAT_00619D4C + i·0x4C) in the game's order, as the tunes' `%s Look at` / `%s Target`
/// and FeView's `%s <bg> …` keys use them.
pub const CITIES: [&str; 4] = ["sd", "atlanta", "detroit", "tokyo"];

/// The city record's +4, the paths' prefix (the shipped `anim/s_…`, `a_…`, `d_…`, `t_…`).
pub const CITY_LETTERS: [&str; 4] = ["s", "a", "d", "t"];

/// The backgrounds' names in FeView's `%s <bg> TL` / `%s <bg> BR` keys (FUN_003232C8), in +0x3C order.
pub const BACKGROUNDS: [&str; 6] = ["MainMenu", "Arcade", "Career", "Options", "Network", "SaveGame"];

/// A record's TL and BR before the tune (FUN_003211D0).
const RECORD: (Vec3, Vec3) = (Vec3::new(-5.0, 5.0, 0.0), Vec3::new(5.0, -5.0, 0.0));
const COLOR: [f32; 4] = [0.8, 0.5, 0.12, 1.0];

/// A screen tune's points for `city` (MenuSimple's tune FUN_003810A0: `%s Look at` → +0x98, `%s Target` → +0xC8;
/// the tune files drop the spaces): (eye, look-at). None when the tune has neither.
pub fn points(tune: &mc3_assets::tune::Tune, city: usize) -> Option<(Vec3, Vec3)> {
    let name = CITIES.get(city)?;
    let (eye, look) = (format!("{name}Target"), format!("{name}Lookat"));
    if tune.get(&eye).is_none() && tune.get(&look).is_none() {
        return None;
    }
    Some((tune.vec3(&eye, Vec3::ZERO), tune.vec3(&look, Vec3::ZERO)))
}

/// FUN_00339A00 (in app state 7, city < 4): the path a screen change from `from` to `to` plays, and the background
/// FUN_00322350 then sets, or None (the change is FUN_00339628's eased move). Screens: 0x14 the main menu, 7
/// MenuGeneral, 0x19 MenuArcade, 0x1C MenuCareer, 0x1E network, 0x28 the save game select, 0x29 the title screen,
/// 6 MenuConfirm. `background` is the wrapper's +0x3C (0x28 back to the main menu takes path 8 on background 3).
pub fn path_for(from: u32, to: u32, background: u32, current: usize) -> Option<(usize, u32)> {
    // MenuConfirm's update (0x34AD84) comes through here only for the title; any other answer switches at once.
    if from == 6 && to != 0x29 {
        return None;
    }
    if to == 0x14 {
        let path = match from {
            7 => PATH_OTOM,
            0x19 => PATH_ATOM,
            0x1C => PATH_CTOM,
            0x1E => PATH_NTOM,
            0x28 if background == 3 => PATH_OTOM,
            0x28 => PATH_STOM,
            // Any other screen leaves +0x6B0 as it was.
            _ => current,
        };
        return Some((path, 0));
    }
    match (from, to) {
        (0x14, 0x19) => Some((PATH_MTOA, 1)),
        (0x14, 0x28) | (6, 0x29) => Some((PATH_MTOS, 5)),
        (0x14, 0x1C) => Some((PATH_MTOC, 2)),
        (0x14, 7) => Some((PATH_MTOO, 3)),
        (0x14, 0x1E) => Some((PATH_MTON, 4)),
        _ => None,
    }
}

/// FUN_00339628: whether a change to screen `to` (from `from`) starts the eased move to `to`'s points. The main menu
/// 0x14 is not in its list, and 7 / 0x19 / 0x1C / 0x1E from the main menu play a path instead; 0x28 only on
/// background 5; 0x29 only from 0x28.
pub fn eases_to(from: u32, to: u32, background: u32) -> bool {
    match to {
        7 | 0x19 | 0x1C | 0x1E => from != 0x14,
        0x28 => background == 5,
        0x29 => from == 0x28,
        8 | 9 | 0xA | 0xC | 0xD | 0xE | 0x33 | 0x1A | 0x1B | 0x1F | 0x20 | 0x26 | 0x27 | 0x2B | 0x2C | 0x2A | 0x2D | 0x2E | 0x2F | 0x32 | 0x39 | 0x3B | 0x3C
        | 0x3D | 0x3E | 0x3F | 0x41 | 0x42 => true,
        _ => false,
    }
}

/// The tune with the points a change to `screen` goes to (the object FUN_00339628 / FUN_00339A00 take: MenuSimple's
/// tune FUN_003810A0, MenuCtrlConfig's FUN_00383C38). The game options 0x41 take MenuCheats' and the credits 0x42
/// MenuCtrlConfig's, not their own. The network screens and the car select (no points) are left out.
pub fn screen_tune(screen: u32) -> Option<&'static str> {
    Some(match screen {
        0x14 => "menumodeselect.ui",
        7 => "menugeneral.ui",
        0x19 => "menuarcade.ui",
        0x1A => "menucustom.ui",
        0x1B => "menucustomracetype.ui",
        0x1C => "menucareer.ui",
        0x28 => "menusavegameselect.ui",
        0x29 => "menutitlescreen.ui",
        0x39 => "menustatsdisplay.ui",
        8 => "menuhud.ui",
        9 => "menuaudio.ui",
        0xA => "menuvideo.ui",
        0xC | 0x42 => "menuctrlconfig.ui",
        0x32 | 0x41 => "menucheats.ui",
        0x3B => "menulanguage.ui",
        0x3C => "menucamera.ui",
        0x3E => "menunickname.ui",
        _ => return None,
    })
}

/// The traffic views' radii (near, spawn, despawn; FUN_00502D78) a screen's activation sets in app state 7, by the
/// city's index; None for a screen that leaves them: the title (0x3631A0), the main menu (0x353CE4), MenuArcade
/// (0x33CE08), MenuCareer (0x348F60) and MenuGeneral (0x35058C).
pub fn traffic_radii(screen: u32, city: usize) -> Option<[f32; 3]> {
    Some(match (screen, city) {
        (0x29, 0) => [85.0, 245.0, 320.0],
        (0x29, 1) => [75.0, 125.0, 160.0],
        (0x29, 3) => [120.0, 149.0, 195.0],
        (0x29, _) => [50.0, 99.0, 105.0],
        (0x14, 0) => [105.0, 155.0, 170.0],
        (0x14, 1) => [125.0, 175.0, 210.0],
        (0x14, 3) => [55.0, 85.0, 170.0],
        (0x14, _) => [114.0, 155.0, 160.0],
        (0x19, 0) => [145.0, 175.0, 210.0],
        (0x19, 1) => [125.0, 175.0, 310.0],
        (0x19, _) => [55.0, 105.0, 120.0],
        (0x1C, 0) => [45.0, 95.0, 100.0],
        (0x1C, 1) => [135.0, 175.0, 210.0],
        (0x1C, _) => [50.0, 99.0, 105.0],
        (7, 0 | 1) => [125.0, 175.0, 210.0],
        (7, _) => [91.0, 135.0, 140.0],
        _ => return None,
    })
}

/// FUN_00344CD8 (the front end's first screen, by DAT_00617984): the path and the background for the screen it
/// opens: the main menu path 9 bg 0, MenuArcade 1 / 1, MenuCareer 0 / 2, the save game select 4 / 5, otherwise the
/// title screen 10 / 6.
pub fn entry(screen: u32) -> (usize, u32) {
    match screen {
        0x14 => (PATH_STOM, 0),
        0x19 => (PATH_MTOA, 1),
        0x1C => (PATH_MTOC, 2),
        0x28 => (PATH_MTOS, 5),
        _ => (PATH_TITLE, 6),
    }
}

/// The wrapper's camera state.
pub struct FeCamera {
    /// +0x50..: FeView's TL / BR per city record and background (`BACKGROUNDS`).
    records: [[(Vec3, Vec3); 6]; 4],
    /// The records' +0x20, `%s <bg> Color`.
    colors: [[[f32; 4]; 6]; 4],
    /// +0x34 / +0x30 (FeView's `Menu Transitions` / `City Transitions`).
    pub move_seconds: f32,
    pub path_seconds: f32,
    /// +0x680: the city's paths (their quantized frames), None where the file is missing.
    pub paths: Vec<Option<Vec<Vec<f32>>>>,
    /// +0x6B0.
    pub path: usize,
    /// +0x3C, the background (6 is kept as 5).
    pub background: u32,
    /// +0x65C / +0x650.
    pub eye: Vec3,
    pub look: Vec3,
    /// DAT_006C2E48: the look-at the camera was last pointed at.
    current_look: Vec3,
    /// DAT_006C2E28 / DAT_006C2E38: the eased move's start look-at and eye.
    start_look: Vec3,
    start_eye: Vec3,
    /// +0x48 (a path plays), +0x49 (the eased move runs).
    playing: bool,
    moving: bool,
    /// +0x6AC: the path's next key, −1 when none plays.
    key: i32,
    /// DAT_00617990: the running path's or move's seconds (the last one started sets it).
    seconds: f32,
    /// +0x4A: set by a path's frames and cleared when the camera is placed; the menus ignore their events meanwhile.
    pub busy: bool,
    /// DAT_00617988: the path's clock, or the move's elapsed seconds (None before its first frame).
    clock: f32,
    started: bool,
    /// The view: the camera's position (+0x34) and rows (+0x10: x, y, z; it looks along −z).
    pub position: Vec3,
    pub rows: [Vec3; 3],
    /// FUN_00322350's named Flash file, loaded (FUN_003206C0) between t 0.15 and 0.35 of a path or past 0.7 of a move.
    pub pending_background: Option<u32>,
    /// The movie's +9: false from a path's start until t 0.75.
    pub movie_shown: bool,
    /// The traffic's view 0 (FUN_00502D98 at 0x322618): a path's first frame puts it at the path's destination, the
    /// wrapper's eye, with +8 = 0 (no look-ahead), and it stays there until the next path.
    pub traffic_view: Option<Vec3>,
    /// The path's first frame: the traffic and the pedestrians start again (FUN_00219D38, FUN_0045E7C8).
    pub restart_city: bool,
    /// The path's first frame: its sound starts (the wrapper's +0x10, volume 1).
    pub transition_sound: bool,
    /// The views' radii the screens last set (`traffic_radii`).
    pub traffic_radii: Option<[f32; 3]>,
}

impl FeCamera {
    pub fn new(paths: Vec<Option<Vec<Vec<f32>>>>) -> FeCamera {
        FeCamera {
            records: [[RECORD; 6]; 4],
            colors: [[COLOR; 6]; 4],
            move_seconds: MOVE_SECONDS,
            path_seconds: PATH_SECONDS,
            paths,
            path: 0,
            background: 0,
            eye: Vec3::ZERO,
            look: Vec3::ZERO,
            current_look: Vec3::ZERO,
            start_look: Vec3::ZERO,
            start_eye: Vec3::ZERO,
            playing: false,
            moving: false,
            key: -1,
            seconds: PATH_SECONDS,
            busy: false,
            clock: 0.0,
            started: false,
            position: Vec3::ZERO,
            rows: [Vec3::X, Vec3::Y, Vec3::Z],
            pending_background: None,
            movie_shown: true,
            traffic_view: None,
            restart_city: false,
            transition_sound: false,
            traffic_radii: None,
        }
    }

    /// FeView's `Menu Transitions` / `City Transitions` (FUN_003232C8), when the tune has them.
    pub fn apply_tune(&mut self, feview: &mc3_assets::tune::Tune) {
        self.move_seconds = feview.f32("MenuTransitions", self.move_seconds);
        self.path_seconds = feview.f32("CityTransitions", self.path_seconds);
        for (colors, city) in self.colors.iter_mut().zip(CITIES) {
            for (c, bg) in colors.iter_mut().zip(BACKGROUNDS) {
                *c = crate::pause::vec4(feview, &format!("{city}{bg}Color"), *c);
            }
        }
        for (records, city) in self.records.iter_mut().zip(CITIES) {
            for (r, bg) in records.iter_mut().zip(BACKGROUNDS) {
                *r = (feview.vec3(&format!("{city}{bg}TL"), r.0), feview.vec3(&format!("{city}{bg}BR"), r.1));
            }
        }
    }

    /// FUN_003225A0: the sense of speed's weight in the front end: 0 unless a path plays (+0x6AC ≠ −1), else with r =
    /// DAT_00617988 / DAT_00617990 4r below 0.25, 1 to 0.75, then 4 (1 − r).
    pub fn blur_weight(&self) -> f32 {
        if self.key == -1 {
            return 0.0;
        }
        let r = self.clock / self.seconds;
        if r < 0.25 {
            r * 4.0
        } else if r <= 0.75 {
            1.0
        } else {
            (1.0 - r) * 4.0
        }
    }

    #[cfg(test)]
    pub fn playing(&self) -> bool {
        self.playing
    }

    #[cfg(test)]
    pub fn moving(&self) -> bool {
        self.moving
    }

    /// FUN_003224C8: start the eased move to (eye, look-at); nothing while a path plays.
    pub fn move_to(&mut self, eye: Vec3, look: Vec3) {
        if self.playing {
            return;
        }
        self.start_look = self.current_look;
        self.look = look;
        self.eye = eye;
        self.seconds = self.move_seconds;
        self.clock = 0.0;
        self.started = false;
        self.moving = true;
    }

    /// FUN_00339D58 from the save game select (0x28): +0x48 cleared, so the next path or move starts over a playing one.
    pub fn interrupt(&mut self) {
        self.playing = false;
    }

    /// FUN_00322350: play path `self.path` and name background `background` (6 becomes 5); nothing while a path plays.
    pub fn play_path(&mut self, background: u32) {
        if self.playing {
            return;
        }
        self.background = if background == 6 { 5 } else { background };
        self.playing = true;
        self.seconds = self.path_seconds;
        self.moving = false;
        self.key = 0;
        self.clock = 0.0;
        self.started = false;
        self.pending_background = Some(background);
    }

    /// FUN_00322E80: the camera at the eye looking at the look-at (FUN_002410D8, world y up).
    fn place(&mut self) {
        self.position = self.eye;
        self.rows = look_rows(self.look - self.eye);
        self.current_look = self.look;
        self.moving = false;
        self.busy = false;
        self.key = -1;
    }

    /// FUN_00322618, once a frame (`dt` the frame's seconds: the move's clock FUN_0041EBA8 is in seconds, the path's
    /// steps 0.033 a frame). Returns the named background when it is loaded.
    pub fn update(&mut self, dt: f32) -> Option<u32> {
        let mut loaded = None;
        let frames = self.paths.get(self.path).and_then(|p| p.as_ref()).map(|p| p.len());
        let Some(frames) = frames else {
            // No path at +0x680[+0x6B0]: the named file loaded, the movie shown, the camera placed (+0x48 stays).
            loaded = self.pending_background.take();
            self.key = -1;
            self.movie_shown = true;
            self.clock = 0.0;
            self.place();
            return loaded;
        };
        if self.key == -1 {
            if !self.moving {
                self.place();
                return None;
            }
            if !self.started {
                self.start_eye = self.position;
                self.clock = 0.0;
                self.started = true;
            } else {
                self.clock += dt;
            }
            let t = self.clock / self.seconds;
            if t > 0.7 {
                loaded = self.pending_background.take();
            }
            if t > 1.0 {
                self.moving = false;
                self.started = false;
                self.clock = 0.0;
                self.position = self.eye;
                self.current_look = self.look;
                self.rows = look_rows(self.look - self.eye);
                return loaded;
            }
            let c = if t > 0.0 { if t < 1.0 { (t * std::f32::consts::PI).cos() } else { -1.0 } } else { 1.0 };
            let e = (1.0 - c) * 0.5;
            let look = self.start_look + (self.look - self.start_look) * e;
            self.current_look = look;
            self.position = self.start_eye + (self.eye - self.start_eye) * e;
            self.rows = look_rows(look - self.position);
            return loaded;
        }
        if self.key as usize >= frames {
            self.key = -1;
            self.clock = 0.0;
            self.playing = false;
            self.place();
            return None;
        }
        if self.key == 0 {
            self.traffic_view = Some(self.eye);
            self.restart_city = true;
            self.transition_sound = true;
        }
        self.busy = true;
        if !self.started {
            self.clock = 0.0;
            self.started = true;
        }
        let t = self.clock / self.seconds;
        self.clock += PATH_STEP * dt * FRAME_RATE;
        if 0.15 < t && t < 0.35 {
            loaded = self.pending_background.take();
        }
        self.movie_shown = 0.75 < t;
        let key = ((t * frames as f32) as usize).min(frames - 1);
        let v = &self.paths[self.path].as_ref().unwrap()[key];
        if v.len() >= 6 {
            self.rows = crate::camfx::euler_rows(Vec3::new(v[3], v[4], v[5]));
            self.position = Vec3::new(v[0], v[1], v[2]);
        }
        self.key = key as i32 + 1;
        loaded
    }

    /// FUN_00322210: the quad of the menus in `city` for the current background (6 is the save game's, 5).
    pub fn panel(&self, city: usize) -> Option<mc3_render::panel::Corners> {
        let (tl, br) = *self.records.get(city)?.get(self.background.min(5) as usize)?;
        Some(mc3_render::panel::corners(tl, br))
    }

    /// FUN_00321A28: the menus' colour in `city` for the current background (FUN_00346AD8: the lists' Reg Color and the
    /// keyboard's character colour).
    pub fn color(&self, city: usize) -> [f32; 4] {
        self.colors.get(city).map_or(COLOR, |c| c[self.background.min(5) as usize])
    }

    /// The view for the renderer: eye, forward (−z row), up (y row).
    pub fn view(&self) -> (Vec3, Vec3, Vec3) {
        (self.position, -self.rows[2], self.rows[1])
    }
}

/// FUN_002410D8: rows from a look direction d: z = −d normalised, x = (z.z, 0, −z.x) normalised, y = z × x; with a
/// vertical d, x = (−z.y, 0, 0) and y = (0, 0, −z.y · x.x), as the game builds them.
pub fn look_rows(d: Vec3) -> [Vec3; 3] {
    let z = (-d).normalize_or_zero();
    if z.x == 0.0 && z.z == 0.0 {
        let x = Vec3::new(-z.y, 0.0, 0.0);
        return [x, Vec3::new(0.0, 0.0, z.x * 0.0 - z.y * x.x), z];
    }
    let x = Vec3::new(z.z, 0.0, -z.x).normalize_or_zero();
    let y = Vec3::new(z.y * x.z - z.z * x.y, z.z * x.x - z.x * x.z, z.x * x.y - z.y * x.x);
    [x, y, z]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: usize) -> Vec<Vec<f32>> {
        (0..n).map(|i| vec![i as f32, 0.0, 0.0, 0.0, 0.0, 0.0]).collect()
    }

    #[test]
    fn a_path_blurs_by_a_trapezoid() {
        let mut c = FeCamera::new(vec![]);
        c.clock = c.seconds * 0.5;
        assert_eq!(c.blur_weight(), 0.0, "no path plays");
        c.key = 1;
        assert_eq!(c.blur_weight(), 1.0);
        c.clock = c.seconds * 0.125;
        assert!((c.blur_weight() - 0.5).abs() < 1e-6);
        c.clock = c.seconds * 0.875;
        assert!((c.blur_weight() - 0.5).abs() < 1e-5);
    }

    #[test]
    fn look_rows_face_the_point() {
        let r = look_rows(Vec3::new(0.0, 0.0, -10.0));
        assert!((r[2] - Vec3::Z).length() < 1e-6);
        assert!((r[0] - Vec3::X).length() < 1e-6);
        assert!((r[1] - Vec3::Y).length() < 1e-6);
        let r = look_rows(Vec3::new(10.0, 0.0, 0.0));
        assert!((-r[2] - Vec3::X).length() < 1e-6);
        assert!((r[1] - Vec3::Y).length() < 1e-6);
    }

    /// 0x322618: a path's first frame puts the traffic's view at the destination and restarts the city, once.
    #[test]
    fn a_path_moves_the_traffic_view_once() {
        let mut c = FeCamera::new(vec![Some(line(10))]);
        let eye = Vec3::new(7.0, 2.0, 1.0);
        c.move_to(eye, Vec3::ZERO);
        c.play_path(6);
        c.update(1.0 / FRAME_RATE);
        assert_eq!(c.traffic_view, Some(eye));
        assert!(std::mem::take(&mut c.restart_city));
        c.update(1.0 / FRAME_RATE);
        assert_eq!(c.traffic_view, Some(eye));
        assert!(!c.restart_city && c.busy);
        assert_eq!(traffic_radii(0x29, 0), Some([85.0, 245.0, 320.0]));
        assert_eq!(traffic_radii(0x28, 0), None);
    }

    #[test]
    fn eased_move_follows_the_cosine() {
        let mut c = FeCamera::new(vec![Some(line(10))]);
        c.eye = Vec3::ZERO;
        c.look = Vec3::new(0.0, 0.0, -1.0);
        c.update(0.0);
        c.move_to(Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, -1.0));
        // The first frame takes the start eye.
        c.update(0.1);
        assert_eq!(c.position, Vec3::ZERO);
        c.update(0.5);
        assert!((c.position.x - 5.0).abs() < 1e-4, "{}", c.position);
        c.update(0.6);
        assert_eq!(c.position, Vec3::new(10.0, 0.0, 0.0));
        assert!(!c.moving());
    }

    #[test]
    fn path_steps_its_keys_and_names_the_background() {
        let mut c = FeCamera::new(vec![Some(line(10))]);
        c.path_seconds = 0.3;
        c.eye = Vec3::new(50.0, 0.0, 0.0);
        c.look = Vec3::new(50.0, 0.0, -1.0);
        c.play_path(6);
        assert_eq!(c.background, 5);
        // 0.033 a frame over 0.3 s: t = 0, 0.11, 0.22 ... keys 0, 1, 2 ...
        c.update(1.0 / FRAME_RATE);
        assert_eq!(c.position.x, 0.0);
        assert!(!c.movie_shown);
        c.update(1.0 / FRAME_RATE);
        assert_eq!(c.position.x, 1.0);
        assert_eq!(c.update(1.0 / FRAME_RATE), Some(6));
        for _ in 0..7 {
            c.update(1.0 / FRAME_RATE);
        }
        assert_eq!(c.position.x, 9.0);
        assert!(c.movie_shown);
        // Past the last key the camera goes to the points.
        c.update(1.0 / FRAME_RATE);
        assert!(!c.playing());
        assert_eq!(c.position, Vec3::new(50.0, 0.0, 0.0));
        // A path ignores a move while it plays.
        c.play_path(0);
        c.move_to(Vec3::ONE, Vec3::ONE);
        assert_eq!(c.eye, Vec3::new(50.0, 0.0, 0.0));
        // Leaving the save game select lets the next change start at once.
        c.interrupt();
        c.move_to(Vec3::ONE, Vec3::ZERO);
        c.play_path(0);
        assert_eq!(c.eye, Vec3::ONE);
    }

    /// FUN_00339628's objects: two screens ease to another screen's points.
    #[test]
    fn option_screens_have_points() {
        assert_eq!(screen_tune(0x41), screen_tune(0x32));
        assert_eq!(screen_tune(0x42), screen_tune(0xC));
        for s in [8, 9, 0xC, 0x32, 0x3B, 0x3C, 0x3E, 0x41, 0x42] {
            assert!(eases_to(7, s, 3) && screen_tune(s).is_some(), "{s:#x}");
        }
    }

    #[test]
    fn transitions_follow_fun_00339a00() {
        assert_eq!(path_for(0x14, 0x1C, 0, 9), Some((PATH_MTOC, 2)));
        assert_eq!(path_for(0x28, 0x14, 5, 4), Some((PATH_STOM, 0)));
        assert_eq!(path_for(0x28, 0x14, 3, 4), Some((PATH_OTOM, 0)));
        assert_eq!(path_for(0x29, 0x14, 5, 10), Some((10, 0)));
        assert_eq!(path_for(0x29, 0x28, 5, 10), None);
        assert!(eases_to(0x29, 0x28, 5));
        assert!(!eases_to(0x14, 0x19, 0));
        assert!(eases_to(0x19, 0x1A, 1));
        assert!(!eases_to(0x28, 0x14, 5));
        // The main menu's message box: no goes back without a path, Quit Game's yes plays the save game select's.
        assert_eq!(path_for(6, 0x14, 0, 9), None);
        assert_eq!(path_for(6, 0x29, 0, 9), Some((PATH_MTOS, 5)));
    }
}

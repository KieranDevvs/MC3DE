//! The career map screen's movie (U-04; frontend.md "Career map (navsys)"): the wrapper FUN_0028EB08 over the
//! `navsys` / `navsys_t` / `navsys_inrace` Flash movie, its 67-variable table DAT_006BDEA8 (filled by FUN_00291148),
//! the fixed texts FUN_002904A0, the opening texts and the per-frame step FUN_0028ECB8.

use crate::flash::{Player, Value};

/// A table entry's kind (+4): an int written (FUN_003207F8) and read back (FUN_00320A38), a number (FUN_00320820),
/// a string (FUN_00320918, sent by FUN_0028F0D0) or a colour int.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Int,
    Number,
    Text,
    Color,
}

/// The mask (+0xBC) of the cruise's `navsys` / `navsys_t`.
pub const CRUISE: u32 = 1;
/// The mask of a race's `navsys_inrace`.
pub const RACE: u32 = 2;

/// The table DAT_006BDEA8 in index order: name (+0xC), kind (+4), mask (+8).
pub const VARS: [(&str, Kind, u32); 67] = {
    use Kind::*;
    [
        ("ShowRace", Int, 1), ("SetAsTarget", Int, 1), ("ViewMovie", Int, 1), ("ExitNavsys", Int, 3), ("selectionX", Int, 1),
        ("selectionY", Int, 1), ("txtPromptMovies", Text, 1), ("txtPromptNavsys", Text, 1), ("txtPromptChangerace", Text, 1),
        ("txtPromptBack", Text, 3), ("txtPromptOk", Text, 3), ("txtPromptL1R1", Text, 1), ("txtPromptSetastarget", Text, 1),
        ("txtLegendYou", Text, 3), ("txtLegendRacers", Text, 3), ("txtLegendMovers", Text, 1), ("txtLegendGarage", Text, 1),
        ("txtLegendCityRacers", Text, 1), ("txtLegendCityRacers_T", Text, 1), ("txtLegendClubRaces", Text, 1),
        ("txtLegendTournaments", Text, 1), ("txtLegendTournamentsClass", Text, 1), ("txtLegendTournamentsVehicle", Text, 1),
        ("txtLegendTournamentsUnavailable", Text, 1), ("txtCar_text", Text, 3), ("txtMoney_text", Text, 3), ("txt_city", Text, 3),
        ("txtCash_text", Text, 3), ("txtProfile_name", Text, 3), ("txtRaceName", Text, 3), ("txtRacePrize", Text, 3),
        ("txtRacePrize2", Text, 3), ("txtRacePrize2Brand", Text, 3), ("txtRacePrizeTitle", Text, 3), ("txtRaceHookman", Text, 1),
        ("txtRaceType", Text, 3), ("txtRaceDifficulty", Text, 3), ("txtRaceDescription", Text, 3), ("txtPromptBoxYes", Text, 1),
        ("txtPromptBoxNo", Text, 1), ("BoxIsOnScreen", Int, 1), ("MiniBoxIsOnScreen", Int, 1), ("CityLocked", Int, 1),
        ("BoxLockedMessage", Int, 1), ("txtLegendChechpoint", Text, 2), ("txtLegendNextCheckpoint", Text, 2),
        ("txtLegendNextNextCheckpoint", Text, 2), ("txtLegendLapCheckpoint", Text, 2), ("txtLegendFinalCheckpoint", Text, 2),
        ("nocontroller", Int, 3), ("txt_nocontroller", Text, 3), ("txt_MovieType", Text, 1), ("colorYou", Color, 3),
        ("colorRacers", Color, 3), ("colorChechpoint", Color, 2), ("colorNextChechpoint", Color, 2), ("colorNextNextChechpoint", Color, 2),
        ("colorLapChechpoint", Color, 2), ("colorFinalChechpoint", Color, 2), ("ShowTriangle", Int, 1), ("updatecolor", Int, 3),
        ("txtMiniBoxLine1", Text, 1), ("txtMiniBoxLine2", Text, 1), ("txtLegendPolice", Text, 3), ("SwitchCityRaces", Int, 1),
        ("txt_progress", Text, 1), ("txt_progressnumber", Int, 1),
    ]
};

/// FUN_002904A0's fixed texts: (variable, string id); each is set only when its mask meets the movie's.
pub const FIXED: [(usize, &str); 31] = [
    (6, "Play Tutorial?"), (7, "Nav System"), (8, "ChangeRace"), (9, "Back"), (10, "Enter"), (11, "ChangeCities"),
    (12, "Set race as destination?"), (13, "You"), (14, "Racers"), (15, "Movers"), (16, "NVGarage"), (17, "City_Races"),
    (18, "City_Races_Tokyo"), (19, "Club_Races"), (20, "Tournament"), (21, "TournamentClassSpecific"),
    (22, "TournamentTypeSpecific"), (23, "TournamentNotQualified"), (24, "Car:"), (25, "Cash:"), (33, "Prize:"), (38, "Yes"),
    (39, "No"), (44, "Checkpoint"), (45, "NextCheckPoint"), (46, "NextNextCheckPoint"), (47, "LapCheckPoint"),
    (48, "finalCheckPoint"), (50, "Controller_0_Disconnect"), (63, "Cop"), (65, "ProgressTokyo"),
];

/// FUN_0028FF50's string sends, in order (every one the step re-sends during its first frames).
const RESEND: [usize; 45] = [
    6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37,
    38, 39, 50, 51, 44, 45, 46, 47, 48, 61, 62, 63, 65,
];

/// FUN_0028EFE8: r, g and b clamped to 0..1, times 255 truncated, as 0xRRGGBB.
pub fn rgb(c: [f32; 4]) -> i32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as i32;
    (b(c[0]) << 16) | (b(c[1]) << 8) | b(c[2])
}

/// The wrapper's state (FUN_0028EB08's object).
#[derive(Clone, Debug)]
pub struct Navsys {
    /// +0xBC: [`CRUISE`] or [`RACE`].
    pub mask: u32,
    /// The table's string holders (+0x10 of each record), by variable.
    pub texts: Vec<String>,
    /// +0x6C: the frames left that send every variable (4 at the opening).
    pub resend: i32,
    /// +0x70 `ShowRace`, +0x74 `ViewMovie`, +0x78 `SetAsTarget`, +0x7C `ExitNavsys`.
    pub show_race: i32,
    pub view_movie: i32,
    pub set_as_target: i32,
    pub exit: i32,
    /// +0x80 / +0x84 `selectionX` / `selectionY`.
    pub selection: (i32, i32),
    /// +0x88 `BoxIsOnScreen`, +0x8C `MiniBoxIsOnScreen`.
    pub box_on: i32,
    pub mini_box_on: i32,
    /// +0x94 `BoxLockedMessage`, +0x9C `ShowTriangle` (+0x90 `CityLocked` and +0x98 `nocontroller` are written by
    /// the selection and the controller message, not ported).
    pub box_locked: i32,
    pub show_triangle: i32,
    /// +0xA0..+0xB8: `colorYou` .. `colorFinalChechpoint` (0xRRGGBB, FUN_0028EFE8).
    pub colors: [i32; 7],
    /// +0xD0 `ShowRace` changed, +0xD1 a change to drop, +0xD2 / +0xD3 the box changed with `ShowRace` 1 / 2
    /// (FUN_00290380 / FUN_00290390), +0xD4 the mini box changed.
    pub show_race_changed: bool,
    pub drop_change: bool,
    pub box_on_map: bool,
    pub box_on_race: bool,
    pub mini_box_changed: bool,
    /// +0xD5: hidden (set by the constructor and FUN_0028EEC8, cleared by FUN_0028EE80).
    pub hidden: bool,
}

impl Navsys {
    /// FUN_0028EB08 with the mask FUN_0028EC60 gives it.
    pub fn new(mask: u32) -> Navsys {
        Navsys {
            mask,
            texts: vec![String::new(); VARS.len()],
            resend: 4,
            show_race: 0,
            view_movie: 0,
            set_as_target: 0,
            exit: 0,
            selection: (0, 0),
            box_on: 0,
            mini_box_on: 0,
            box_locked: 1,
            show_triangle: 1,
            colors: [0; 7],
            show_race_changed: false,
            drop_change: false,
            box_on_map: false,
            box_on_race: false,
            mini_box_changed: false,
            hidden: true,
        }
    }

    fn sent(&self, i: usize) -> bool {
        VARS[i].2 & self.mask != 0
    }

    /// FUN_00290E98 into a record's holder (only kind-2 records hold text).
    pub fn set_text(&mut self, i: usize, text: &str) {
        if VARS[i].1 == Kind::Text {
            self.texts[i] = text.to_string();
        }
    }

    /// FUN_002904A0: the fixed texts of the movie's mask, looked up by id.
    pub fn fixed_texts(&mut self, lookup: impl Fn(&str) -> String) {
        for &(i, id) in &FIXED {
            if self.sent(i) {
                let t = lookup(id);
                self.set_text(i, &t);
            }
        }
    }

    // FUN_0026F8B8 replaces the previous selection. Both the wrapper's resend
    // buffers and the live movie need updating, including on a reused screen.
    fn panel_defaults(&mut self, strings: &crate::strings::Strings, prompt: &str) {
        for i in (29..=37).chain([61, 62]) {
            self.set_text(i, "");
        }
        self.set_text(12, strings.get(prompt));
    }

    fn panel_send(&self, p: &mut Player) {
        for i in [12, 29, 30, 31, 32, 33, 34, 35, 36, 37, 61, 62] {
            self.send(p, i);
        }
    }

    fn panel_prize(&mut self, strings: &crate::strings::Strings, prize: Option<i32>) {
        if let Some(cash) = prize.filter(|&n| n >= 0) {
            self.set_text(33, strings.get("Prize:"));
            self.set_text(30, &crate::loadscreen::money(cash));
        }
    }

    /// Read the exact open-race record. Recomputing the prize would advance
    /// the career RNG, and the last race's payout is rank-adjusted.
    pub fn race_panel(&mut self, p: &mut Player, c: &crate::career_root::Career, strings: &crate::strings::Strings, uid: Option<u16>) {
        self.panel_defaults(strings, "Set race as destination?");
        let index = match uid {
            Some(id) => c.kb.find_open(id),
            None => c.kb.current_index(),
        };
        if let Some(o) = index.and_then(|i| c.kb.open.get(i)) {
            let (city, race) = (o.r.city as usize, o.r.race as usize);
            if let Some(name) = c.t.races.get(city).and_then(|l| l.get(race)) {
                self.set_text(29, strings.lookup(&format!("CM_{name}")).unwrap_or_else(|| strings.get(name)));
            }
            if let Some(id) = c.t.recs.get(city).and_then(|l| l.get(race))
                .and_then(|r| crate::frontend::race_type_label(r.race_type, r.laps == 1))
            {
                self.set_text(37, strings.get(id));
            }
            if let Some(name) = c.t.hookmen.get(city).and_then(|l| l.get(o.r.hookman as usize)) {
                self.set_text(34, strings.get(name));
            }
            if o.is_filler() {
                let tokyo = city == 3 && !c.t.generic("TokyoRacesComplete").is_some_and(|id|
                    c.u.is_unlocked(&c.kb.p, crate::career::Kind::Builtin(crate::career::reward::GENERIC), id, false));
                self.set_text(61, strings.get(if tokyo { "nv_tokyoRaceMiniBoxMsg" } else { "nv_cityRaceMiniBoxMsg" }));
            } else if let Some(class) = crate::hud::VEHICLE_CLASSES.get(o.r.side_quest as usize) {
                self.set_text(61, strings.get(&format!("nv_{class}")));
            }
            self.panel_prize(strings, (o.prize >= 0.0).then_some(o.prize as i32));
        }
        self.panel_send(p);
    }

    pub fn destination_enabled(&mut self, p: &mut Player, enabled: bool) {
        self.box_locked = i32::from(!enabled);
        self.write(p, 43, self.box_locked);
    }

    /// FUN_0026F0C8 / FUN_00290248 and prompt types 7 and 8 of FUN_0026F8B8.
    pub fn challenge_panel(&mut self, p: &mut Player, c: &crate::career_root::Career, strings: &crate::strings::Strings, uid: u16, following: bool) {
        self.race_panel(p, c, strings, Some(uid));
        self.set_text(12, strings.get(if following { "Continue Follow?" } else { "Continue meet me there?" }));
        self.send(p, 12);
        self.open_challenge(p);
    }

    fn open_challenge(&mut self, p: &mut Player) {
        self.destination_enabled(p, true);
        self.show_triangle = 0;
        self.write(p, 59, 0);
        self.show_race = 1;
        self.show_race_changed = false;
        self.drop_change = true;
        self.write(p, 0, 1);
    }

    /// FUN_0026F8B8 prompt types 2 and 3, and the class / group requirements.
    pub fn route_panel(&mut self, p: &mut Player, strings: &crate::strings::Strings, event: &crate::nav_events::Event, prompt: Option<&str>) {
        if let Some(key) = prompt {
            self.set_text(12, strings.get(key));
            self.send(p, 12);
        }
        let class = crate::hud::VEHICLE_CLASSES.get(event.class as usize);
        let group = crate::career::GROUPS.get(event.group as usize);
        if let Some(name) = class {
            let key = if event.kind == crate::nav_events::EventKind::Tournament {
                format!("nv_cc_{name}")
            } else {
                format!("nv_{name}")
            };
            self.set_text(61, strings.get(&key));
            self.send(p, 61);
        }
        if let Some(name) = group {
            let row = if class.is_some() { 62 } else { 61 };
            let key = format!("nv_cc_group_{name}");
            self.set_text(row, strings.lookup(&key).unwrap_or(name));
            self.send(p, row);
        }
    }

    pub fn clip_panel(&mut self, p: &mut Player, strings: &crate::strings::Strings, clip: &crate::nav_movies::Clip) {
        self.panel_defaults(strings, "Play Movie?");
        self.set_text(29, strings.get(&clip.name));
        self.set_text(51, strings.get(&format!("nv_{}", clip.category)));
        self.send(p, 51);
        self.destination_enabled(p, true);
        self.panel_send(p);
    }

    pub fn event_panel(&mut self, p: &mut Player, c: &crate::career_root::Career, strings: &crate::strings::Strings, event: &crate::nav_events::Event) {
        use crate::nav_events::EventKind;
        if let Some(uid) = event.uid {
            self.race_panel(p, c, strings, Some(uid));
            if self.texts[61].is_empty() {
                self.set_text(61, &event.name);
                self.send(p, 61);
            }
            return;
        }
        self.panel_defaults(strings, match event.kind {
            EventKind::Garage => "Set garage as destination?",
            EventKind::Mover => "Set movers as destination?",
            _ => "Set race as destination?",
        });
        self.set_text(29, &event.name);
        self.set_text(61, &event.name);
        if matches!(event.kind, EventKind::Tournament) {
            self.set_text(37, strings.get("Tournament"));
            self.panel_prize(strings, event.prize);
        }
        self.panel_send(p);
    }

    /// FUN_0028EF60: an int or colour (kinds 0 / 3) or number (1) written when the mask meets.
    fn write(&self, p: &mut Player, i: usize, v: i32) {
        let (name, kind, _) = VARS[i];
        if !self.sent(i) || kind == Kind::Text {
            return;
        }
        p.set_global(name, if kind == Kind::Number { Value::Float(v as f32) } else { Value::Int(v) });
    }

    /// FUN_0028F0D0: a string sent when the mask meets.
    fn send(&self, p: &mut Player, i: usize) {
        let (name, kind, _) = VARS[i];
        if self.sent(i) && kind == Kind::Text {
            p.set_global(name, Value::Str(self.texts[i].clone()));
        }
    }

    /// FUN_0028F158: an int read back (kind 0 only).
    fn read(&self, p: &Player, i: usize, into: &mut i32) {
        if VARS[i].1 == Kind::Int {
            *into = p.get_global(VARS[i].0).int();
        }
    }

    /// FUN_0028FF50: every string, then the ints the wrapper keeps.
    fn send_all(&self, p: &mut Player) {
        for &i in &RESEND {
            self.send(p, i);
        }
        self.write(p, 0x2B, self.box_locked);
        self.write(p, 4, self.selection.0);
        self.write(p, 5, self.selection.1);
        for (k, &c) in self.colors.iter().enumerate() {
            self.write(p, 0x34 + k, c);
        }
        self.write(p, 0x3B, self.show_triangle);
        self.write(p, 0x3C, 1);
    }

    /// Reuse the HUD wrapper after FUN_0028EEC8. A different movie mask starts a fresh session.
    pub fn resume(hidden: Option<Self>, mask: u32) -> Self {
        hidden.filter(|n| n.mask == mask).unwrap_or_else(|| Self::new(mask))
    }

    /// FUN_0028EE80: the movie shown and every variable sent.
    pub fn show(&mut self, p: &mut Player) {
        self.send_all(p);
        self.hidden = false;
    }

    /// FUN_0028EEC8: `ShowRace` 1, the read-backs 0, four frames of resends, hidden.
    pub fn hide(&mut self, p: &mut Player) {
        self.show_race = 1;
        self.view_movie = 0;
        self.drop_change = false;
        self.set_as_target = 0;
        self.exit = 0;
        self.resend = 4;
        self.write(p, 0, 1);
        self.write(p, 2, 0);
        self.write(p, 1, 0);
        self.write(p, 3, 0);
        self.hidden = true;
    }

    /// FUN_0028ECB8: the frame's reads (after four frames of resends) and the movie's fixed step (FUN_00320AE8).
    pub fn step(&mut self, p: &mut Player) -> anyhow::Result<()> {
        if self.hidden {
            return Ok(());
        }
        self.show_race_changed = false;
        if self.resend >= 1 {
            self.resend -= 1;
            self.send_all(p);
            self.write(p, 0, self.show_race);
        } else {
            let before = self.show_race;
            let mut v = before;
            self.read(p, 0, &mut v);
            if self.drop_change {
                if v != before {
                    self.write(p, 0, before);
                } else {
                    self.drop_change = false;
                }
            } else {
                self.show_race = v;
                self.show_race_changed = v != before;
            }
        }
        let (mut a, mut b, mut c) = (self.view_movie, self.set_as_target, self.exit);
        self.read(p, 2, &mut a);
        self.read(p, 1, &mut b);
        self.read(p, 3, &mut c);
        (self.view_movie, self.set_as_target, self.exit) = (a, b, c);
        let before = self.box_on;
        let mut v = before;
        self.read(p, 0x28, &mut v);
        self.box_on = v;
        (self.box_on_map, self.box_on_race) = match (v != before, self.show_race) {
            (true, 1) => (true, false),
            (true, 2) => (false, true),
            _ => (false, false),
        };
        let before = self.mini_box_on;
        let mut v = before;
        self.read(p, 0x29, &mut v);
        self.mini_box_on = v;
        self.mini_box_changed = v != before;
        p.update(0.033)
    }

    /// FUN_002704B0: the legend's colours from the map's shared colours (`hudMapSharedAllTypes`, DAT_00625DFC):
    /// `colorYou` PlayerColor (+0x20), `colorRacers` CruisingHookColor (+0xD0); in a race also `colorChechpoint`
    /// InactiveCheckointColor (+0x390) times its alpha, `colorLapChechpoint` LastLapCheckpointColor (+0x3B0),
    /// `colorFinalChechpoint` LastCheckpointColor (+0x3A0) and FUN_002705A0's next two (`race`: the racer's next
    /// checkpoint +0x30, the checkpoint count +0x24, the laps left +0x14); then `updatecolor` 1 (FUN_0028FD70).
    pub fn legend_colors(&mut self, p: &mut Player, shared: &mc3_assets::tune::Tune, race: Option<(i32, i32, i32)>) {
        let c = |k: &str| {
            let v: Vec<f32> = shared.get(k).map(|v| v.iter().filter_map(|s| s.parse().ok()).collect()).unwrap_or_default();
            [0, 1, 2, 3].map(|i| v.get(i).copied().unwrap_or(0.0))
        };
        let times_alpha = |v: [f32; 4]| [v[0] * v[3], v[1] * v[3], v[2] * v[3], v[3]];
        let mut set = |n: &mut Navsys, k: usize, v: [f32; 4]| {
            n.colors[k] = rgb(v);
            n.write(p, 0x34 + k, n.colors[k]);
        };
        set(self, 0, c("PlayerColor"));
        set(self, 1, c("CruisingHookColor"));
        if let Some((next, count, laps_left)) = race {
            set(self, 2, times_alpha(c("InactiveCheckointColor")));
            set(self, 5, c("LastLapCheckpointColor"));
            set(self, 6, c("LastCheckpointColor"));
            let last = if laps_left < 2 { "LastCheckpointColor" } else { "LastLapCheckpointColor" };
            set(self, 3, c(if next + 1 == count { last } else { "ActiveCheckointColor" }));
            let second = if next + 2 == count && next + 1 < count { last } else { "SecondNextCheckointColor" };
            set(self, 4, times_alpha(c(second)));
        }
        self.write(p, 0x3C, 1);
    }

    /// FUN_00290328: `ExitNavsys` read set.
    pub fn exiting(&self) -> bool {
        self.exit != 0
    }

    /// The movie's name for the mask and the shown city (FUN_0026E3A0 / FUN_0026ED40).
    pub fn movie_name(mask: u32, city: usize) -> &'static str {
        match (mask, city) {
            (RACE, _) => "navsys_inrace",
            (_, 3) => "navsys_t",
            _ => "navsys",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_reads_like_fun_00291148() {
        assert_eq!(VARS[3], ("ExitNavsys", Kind::Int, 3));
        assert_eq!(VARS[26], ("txt_city", Kind::Text, 3));
        assert_eq!(VARS[44], ("txtLegendChechpoint", Kind::Text, 2));
        assert_eq!(VARS[52], ("colorYou", Kind::Color, 3));
        assert_eq!(VARS[66], ("txt_progressnumber", Kind::Int, 1));
    }

    #[test]
    fn fixed_texts_follow_the_mask() {
        let mut n = Navsys::new(RACE);
        n.fixed_texts(|id| format!("<{id}>"));
        assert_eq!((n.texts[9].as_str(), n.texts[7].as_str(), n.texts[44].as_str()), ("<Back>", "", "<Checkpoint>"));
        let mut n = Navsys::new(CRUISE);
        n.fixed_texts(|id| id.to_string());
        assert_eq!((n.texts[16].as_str(), n.texts[44].as_str(), n.texts[65].as_str()), ("NVGarage", "", "ProgressTokyo"));
    }

    #[test]
    fn legend_colours_pack_like_fun_0028efe8() {
        assert_eq!(rgb([1.0, 0.5, 0.0, 1.0]), 0xFF7F00);
        assert_eq!(rgb([1.5, -1.0, 0.164056, 0.5]), 0xFF0029);
        let shared = mc3_assets::tune::Tune::parse(
            "s {\n PlayerColor 0.32 1 0 1\n CruisingHookColor 0.3 0.8 0.8 1\n ActiveCheckointColor 1 0.5 0.1 1\n InactiveCheckointColor 1 1 0.2 0.5\n LastCheckpointColor 1 0.2 0 1\n LastLapCheckpointColor 0.1 0.8 0 1\n SecondNextCheckointColor 1 0.5 0.1 0.5\n}\n",
        );
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/navsys_inrace.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        let mut p = Player::new(mc3_assets::flash::FlashPack::parse(data).unwrap()).unwrap();
        let mut n = Navsys::new(RACE);
        // Next is the second-last checkpoint of the last lap: next-next is the final one.
        n.legend_colors(&mut p, &shared, Some((3, 5, 1)));
        assert_eq!(n.colors, [rgb([0.32, 1.0, 0.0, 1.0]), rgb([0.3, 0.8, 0.8, 1.0]), rgb([0.5, 0.5, 0.1, 0.5]), rgb([1.0, 0.5, 0.1, 1.0]), rgb([1.0, 0.2, 0.0, 1.0]), rgb([0.1, 0.8, 0.0, 1.0]), rgb([1.0, 0.2, 0.0, 1.0])]);
        assert_eq!(p.get_global("colorYou").int(), n.colors[0]);
        assert_eq!(p.get_global("updatecolor").int(), 1);
    }

    #[test]
    fn the_movie_is_named_by_mask_and_city() {
        assert_eq!((Navsys::movie_name(CRUISE, 0), Navsys::movie_name(CRUISE, 3), Navsys::movie_name(RACE, 3)), ("navsys", "navsys_t", "navsys_inrace"));
    }

    #[test]
    fn race_reopen_keeps_hide_state_until_the_game_changes() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/navsys_inrace.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        let mut p = Player::new(mc3_assets::flash::FlashPack::parse(data).unwrap()).unwrap();
        let mut n = Navsys::resume(None, RACE);
        assert_eq!(n.show_race, 0);
        n.show(&mut p);
        n.step(&mut p).unwrap();
        n.hide(&mut p);
        let mut n = Navsys::resume(Some(n), RACE);
        n.show(&mut p);
        assert_eq!((n.show_race, n.resend, n.exiting()), (1, 4, false));
        n.step(&mut p).unwrap();
        assert_eq!(n.resend, 3);
        assert_eq!(Navsys::resume(Some(n), CRUISE).show_race, 0);
    }

    #[test]
    fn challenge_continue_and_drop_are_distinct_across_reopens() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/navsys.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        let mut n = Navsys::new(CRUISE);
        for keep in [true, false, true] {
            let mut p = Player::new(mc3_assets::flash::FlashPack::parse(data.clone()).unwrap()).unwrap();
            n.show(&mut p);
            n.open_challenge(&mut p);
            let mut drops = 0;
            for key in [0, if keep { 4096 } else { 0 }, 64] {
                for frame in 0..45 {
                    p.set_pad(if frame < 4 { key } else { 0 });
                    n.step(&mut p).unwrap();
                    if n.show_race_changed && n.show_race == 0 {
                        drops += 1;
                    }
                }
                if key == 0 {
                    assert_eq!(n.show_race, 1);
                    assert_eq!(p.get_global("ShowTriangle").int(), 0);
                }
            }
            assert_eq!(n.set_as_target, i32::from(keep));
            assert_eq!(drops, i32::from(!keep));
            n.hide(&mut p);
        }
    }

    #[test]
    fn only_enabled_and_confirmed_destinations_set_the_target() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/navsys.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        for (enabled, confirm) in [(true, true), (true, false), (false, true)] {
            let mut p = Player::new(mc3_assets::flash::FlashPack::parse(data.clone()).unwrap()).unwrap();
            let mut n = Navsys::new(CRUISE);
            n.show(&mut p);
            n.destination_enabled(&mut p, enabled);
            for key in [0, 64, if confirm {4096} else {0}, 64] {
                for frame in 0..50 {
                    p.set_pad(if frame < 4 {key} else {0});
                    n.step(&mut p).unwrap();
                }
            }
            assert_eq!(n.set_as_target, i32::from(enabled && confirm));
        }
    }

    #[test]
    fn the_shipped_movie_takes_its_texts_and_steps() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/navsys.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        let mut p = Player::new(mc3_assets::flash::FlashPack::parse(data).unwrap()).unwrap();
        let mut n = Navsys::new(CRUISE);
        n.fixed_texts(|id| id.to_string());
        n.set_text(26, "San Diego");
        n.show(&mut p);
        for _ in 0..6 {
            n.step(&mut p).unwrap();
        }
        assert_eq!(p.get_global("txt_city").text(), "San Diego");
        assert_eq!(p.get_global("txtLegendGarage").text(), "NVGarage");
        assert!(!n.exiting());

        // A late selection is sent after the initial resend window, then
        // a garage selection clears the previous race's prize.
        let strings = crate::strings::Strings::default();
        n.panel_defaults(&strings, "Set race as destination?");
        n.panel_prize(&strings, Some(300));
        n.panel_send(&mut p);
        assert_eq!(p.get_global("txtRacePrize").text(), "$300");
        n.panel_defaults(&strings, "Set garage as destination?");
        n.panel_send(&mut p);
        assert_eq!(p.get_global("txtRacePrize").text(), "");
        assert_eq!(p.get_global("txtPromptSetastarget").text(), "Set garage as destination?");
    }
}

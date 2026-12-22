//! Career map host. The Flash timeline handles the confirmation and cancel keys.
use crate::{
    App, NavsysScreen, career, fecam,
    flash::Value,
    hud,
    nav_events::{self, Event, EventKind},
    navsys,
};

pub struct Menu {
    pub home: usize,
    car: Option<(i32, i32)>,
    clips: Vec<crate::nav_movies::Clip>,
    clip: usize,
    illustration: Option<String>,
    challenge: Option<(Event, bool)>,
    lists: [Vec<Event>; 4],
    selected: [usize; 4],
    pub locked: [bool; 4],
}

fn cycle(i: usize, count: usize, back: bool) -> usize {
    if count == 0 {
        return 0;
    }
    if back {
        (i + count - 1) % count
    } else {
        (i + 1) % count
    }
}

pub fn same_destination(e: &Event, target: &Event) -> bool {
    match target.uid {
        Some(uid) => e.uid == Some(uid) && e.race == target.race,
        None => {
            e.uid.is_none() && e.kind == target.kind && e.pos == target.pos && e.name == target.name
        }
    }
}

/// FUN_0026F8B8's prompt +0x294: the question and whether it is only a notice (`BoxLockedMessage`: the movie then
/// never sets `SetAsTarget`). 3 another city, 2 a car that does not fit, 4 a garage, 5 the movers, 1 a race.
fn prompt(home: usize, city: usize, e: &Event, car: Option<(i32, i32)>) -> (&'static str, bool) {
    if home != city {
        ("Change city to race?", true)
    } else if !e.fits(car) {
        ("Change car in garage?", true)
    } else {
        (match e.kind {
            EventKind::Garage => "Set garage as destination?",
            EventKind::Mover => "Set movers as destination?",
            _ => "Set race as destination?",
        }, false)
    }
}

fn vehicle(app: &App) -> Option<(i32, i32)> {
    let v = app
        .career
        .as_ref()?
        .t
        .vehicle_recs
        .get(app.game.vehicle_id? as usize)?;
    Some((v.group, v.class))
}

impl Menu {
    pub fn new(app: &App, home: usize, mask: u32) -> Self {
        let mut m = Self {
            home,
            car: vehicle(app),
            challenge: None,
            clips: Vec::new(),
            clip: 0,
            illustration: None,
            lists: Default::default(),
            selected: [0; 4],
            locked: [false; 4],
        };
        if mask != navsys::CRUISE {
            return m;
        }
        if let (Some(c), Some(tune)) = (&app.career, &app.game.tune_dir) {
            m.clips = crate::nav_movies::available(c, tune);
        }
        let hooks = &app.game.hookmen;
        if let Some(k) = hooks.followed.or(hooks.raced) {
            if let Some(h) = app
                .game
                .opponents
                .iter()
                .filter_map(|o| o.hook.as_ref())
                .nth(k)
            {
                let event = app.career.as_ref().and_then(|c| {
                    let o = &c.kb.open[c.kb.find_open(h.uid)?];
                    nav_events::race_event(c, &app.game.strings, o, nav_events::hookman_position(app, o))
                });
                if let Some(event) = event {
                    m.challenge = Some((event, hooks.followed.is_some()));
                    return m;
                }
            }
        }
        // FUN_0026F000: every city's list, each on its garage (FUN_0026F660; Tokyo's on its first record), the shown
        // one on the kept target (FUN_0026F4E0).
        for city in 0..4 {
            m.lists[city] = nav_events::collect(app, city);
            if city < 3 {
                m.selected[city] = m.lists[city].iter().position(|e| e.kind == EventKind::Garage).unwrap_or(0);
            }
            m.locked[city] = city != home
                && app.career.as_ref().is_some_and(|c| !career::city_rule(&c.u, &c.kb.p, city));
        }
        if let Some(target) = &app.game.nav_target
            && let Some(k) = m.lists[home].iter().position(|e| same_destination(e, target))
        {
            m.selected[home] = k;
        }
        m
    }
    /// FUN_0026F5C8, tried first by the cruise's list set-up (FUN_0026F4E0 / FUN_0026F660): while the map prompt
    /// holds an announcement, its city (+0x8C; 5 the session's) is shown and the record whose name equals the held
    /// name (+0x88; FUN_002A4210 → FUN_00435F40) is selected. Returns the city on a match.
    pub fn select_announced(&mut self, city: i32, name: &str) -> Option<usize> {
        if self.challenge.is_some() {
            return None;
        }
        let city = if city == 5 { self.home } else { usize::try_from(city).ok().filter(|&c| c < 4)? };
        let k = self.lists[city].iter().position(|e| e.name == name)?;
        self.selected[city] = k;
        // FUN_0026F4E0's loop then sets every other city of 0..2 to its garage record (FUN_00289CD0: the career map's
        // records 0..3 are `sd_garage`, `atl_garage`, `det_garage`, `tok_garage`; FUN_002A4180 matches by name), which
        // takes the session's city off its kept target.
        if city != self.home && self.home < 3 {
            if let Some(g) = self.lists[self.home].iter().position(|e| e.kind == EventKind::Garage) {
                self.selected[self.home] = g;
            }
        }
        Some(city)
    }

    fn event(&self, city: usize) -> Option<&Event> {
        self.lists[city].get(self.selected[city])
    }
}

impl NavsysScreen {
    pub fn map_state(&self) -> serde_json::Value {
        let event = self.menu.event(self.city);
        serde_json::json!({
            "city": self.city, "locked": self.menu.locked[self.city],
            "name": event.map(|e| &e.name), "count": self.menu.lists[self.city].len(),
            "prompt": event.map(|e| prompt(self.menu.home, self.city, e, self.menu.car).0),
            "kind": event.map(|e| format!("{:?}", e.kind)), "x": event.map(|e| e.pos.x), "image": self.menu.illustration,
            "line": [&self.n.texts[61], &self.n.texts[62]], "description": &self.n.texts[37],
            "panel": self.n.show_race, "clips": self.menu.clips.len(),
            "clip": self.menu.clips.get(self.menu.clip).map(|c| &c.name),
        })
    }

    pub fn refresh_panel(&mut self, app: &App) {
        let Some(c) = &app.career else { return };
        let strings = &app.game.strings;
        if self.n.mask == navsys::RACE {
            // FUN_0026F108.
            let current = c.kb.current_index().and_then(|i| c.kb.open.get(i));
            if let Some(e) = current.and_then(|o| nav_events::race_event(c, strings, o, None)) {
                self.n.event_panel(&mut self.player, strings, &e, ("Set race as destination?", false));
            }
            return;
        }
        let city = strings.get(fecam::CITIES[self.city]);
        self.n.set_text(26, city);
        self.player.set_global("txt_city", Value::Str(city.into()));
        if let Some((event, following)) = &self.menu.challenge {
            self.n
                .challenge_panel(&mut self.player, strings, event, *following);
            return;
        }
        let locked = self.menu.locked[self.city];
        self.menu.illustration = self.menu.event(self.city).zip(app.game.tune_dir.as_deref()).and_then(|(e, tune)| e.image(std::path::Path::new(tune)));
        self.player
            .set_global("CityLocked", Value::Int(locked as i32));
        self.n.destination_enabled(
            &mut self.player,
            !locked && self.menu.event(self.city).is_some(),
        );
        self.n.show_triangle = self.menu.event(self.city).is_some() as i32;
        self.player
            .set_global("ShowTriangle", Value::Int(self.n.show_triangle));
        if let Some(e) = self.menu.event(self.city) {
            let prompt = prompt(self.menu.home, self.city, e, self.menu.car);
            self.n.event_panel(&mut self.player, strings, e, prompt);
            log::info!(
                "navsys city {} entry {}/{} {:?} {} {:?}",
                self.city,
                self.menu.selected[self.city] + 1,
                self.menu.lists[self.city].len(),
                e.kind,
                e.name,
                e.pos
            );
        } else {
            for i in [29, 30, 31, 32, 34, 35, 36, 37, 61, 62] {
                self.n.set_text(i, "");
                self.player
                    .set_global(navsys::VARS[i].0, Value::Str(String::new()));
            }
            log::info!("navsys city {} locked {locked}", self.city);
        }
    }
    /// FUN_0026E7E0: with the box up, `raceDesc` for a record (`ShowRace` 1), or `movieDesc` and over it
    /// `tutFlagImage` (`hud_tutorial_small`, set on opening at 0x26E59C; careerhud.ui 34 × 34 at (170, 89)) for a clip.
    pub fn panel_images(&self) -> Vec<(&'static str, String)> {
        if self.n.box_on == 0 {
            return Vec::new();
        }
        match self.n.show_race {
            1 => self.menu.illustration.iter().map(|i| ("raceDesc", i.clone())).collect(),
            2 => self.menu.clips.get(self.menu.clip).map_or_else(Vec::new, |clip| {
                vec![("movieDesc", clip.texture.clone()), ("tutFlagImage", "hud_tutorial_small".to_owned())]
            }),
            _ => Vec::new(),
        }
    }

    fn refresh_clip(&mut self, app: &App) {
        if let Some(clip) = self.menu.clips.get(self.menu.clip) {
            self.n.clip_panel(&mut self.player, &app.game.strings, clip);
            log::info!(
                "navsys clip {}/{} {}",
                self.menu.clip + 1,
                self.menu.clips.len(),
                clip.name
            );
        }
    }

    /// Keep the paused cruise and map selection alive during playback. Never report a
    /// replay to the career movie task or advance its unlocks.
    pub fn movie_panel(&mut self, app: &mut App) -> bool {
        if self.n.mask != navsys::CRUISE || self.menu.challenge.is_some() {
            return false;
        }
        if self.n.show_race_changed {
            if self.n.show_race == 2 {
                self.refresh_clip(app);
            }
            if self.n.show_race == 0 {
                self.refresh_panel(app);
            }
        }
        if self.n.view_movie == 2
            && let Some(clip) = self.menu.clips.get(self.menu.clip)
        {
            let name = format!("{}/{}", clip.category, clip.name);
            log::info!("navsys replay {name}");
            self.n.view_movie = 0;
            self.n.exit = 0;
            self.n.set_as_target = 0;
            self.n.show_race = 2;
            self.close_in = -1;
            for key in ["ExitNavsys", "SetAsTarget", "ViewMovie"] {
                self.player.set_global(key, Value::Int(0));
            }
            self.player.set_global("ShowRace", Value::Int(2));
            app.movie_queue.push_back(name);
            return true;
        }
        self.n.show_race == 2 && !self.n.exiting()
    }

    pub fn menu_input(&mut self, app: &App, mut pad: u32, pressed: u32) -> u32 {
        if self.n.mask != navsys::CRUISE || self.menu.challenge.is_some() {
            return pad;
        }
        if self.n.show_race == 2 {
            if self.n.view_movie == 0
                && matches!(pressed & 0xf000, 0x1000 | 0x2000 | 0x4000 | 0x8000)
            {
                self.menu.clip =
                    cycle(self.menu.clip, self.menu.clips.len(), pressed & 0x9000 != 0);
                self.sounds.push(if pressed & 0x9000 != 0 { "UI_NAV3_LEFT" } else { "UI_NAV4_RIGHT" });
                self.refresh_clip(app);
            }
            return pad;
        }
        // FUN_0026F1A8. Freeze the city and selection while a confirmation is up.
        if self.player.get_global("ShowRace").int() != 0
            || self.player.get_global("BoxIsOnScreen").int() != 0
        {
            return pad;
        }
        let city = self.city;
        let count = self.menu.lists[city].len();
        if matches!(pressed & 0xf000, 0x1000 | 0x2000 | 0x4000 | 0x8000) && count > 1 {
            self.menu.selected[city] =
                cycle(self.menu.selected[city], count, pressed & 0x9000 != 0);
            self.sounds.push(if pressed & 0x9000 != 0 { "UI_NAV3_LEFT" } else { "UI_NAV4_RIGHT" });
            self.refresh_panel(app);
        } else if city != 3 && matches!(pressed & 12, 4 | 8) && pad & 12 != 12 {
            self.city = cycle(city, 3, pressed & 4 != 0);
            self.sounds.push(if pressed & 4 != 0 { "UI_NAV3_LEFT" } else { "UI_NAV4_RIGHT" });
            self.refresh_panel(app);
        }
        if self.menu.locked[self.city] || self.menu.event(self.city).is_none() {
            pad &= !0x40
        }
        pad
    }
    pub fn resolve_destination(&mut self, app: &mut App) -> bool {
        if self.menu.challenge.is_some() {
            if self.n.set_as_target == 1 {
                return true;
            }
            if self.n.show_race_changed && self.n.show_race == 0 {
                app.drop_challenge();
                self.menu = Menu::new(app, self.city, self.n.mask);
                self.refresh_panel(app);
            }
            return false;
        }
        if self.n.mask != navsys::CRUISE || self.n.set_as_target != 1 || self.menu.locked[self.city]
        {
            return false;
        }
        let Some(e) = self.menu.event(self.city) else {
            return false;
        };
        let Some(c) = app.career.as_ref() else {
            return false;
        };
        if e.uid.is_some_and(|uid| c.kb.find_open(uid).is_none()) {
            return false;
        }
        if prompt(self.menu.home, self.city, e, self.menu.car).1 {
            return false;
        }
        log::info!("navsys destination {} {:?}", e.name, e.pos);
        app.game.nav_target = Some(e.clone());
        true
    }
    pub fn draw_destinations(
        &mut self,
        hd: &hud::Hud,
        input: &hud::HudInput,
        target: Option<&Event>,
        area: [f32; 4],
        rect: (f32, f32, f32, f32),
        out: &mut Vec<mc3_render::ui::Sprite>,
    ) {
        if self.n.mask != navsys::CRUISE {
            return;
        }
        hd.nav_events(
            input,
            area,
            rect,
            &self.menu.lists[self.city],
            target.and_then(|t| self.menu.lists[self.city].iter().position(|e| same_destination(e, t))),
            self.menu.car,
            out,
        );
        let [x0, x1, y0, y1] = self.player.pack.stage;
        let point = self
            .menu
            .event(self.city)
            .and_then(|e| hud::nav_point(input, area, e.pos))
            .map(|(x, y)| {
                (
                    (x0 + x * (x1 - x0)).round() as i32,
                    (y0 + y * (y1 - y0)).round() as i32,
                )
            })
            .unwrap_or((1500, 320));
        self.n.selection = point;
        self.player.set_global("selectionX", Value::Int(point.0));
        self.player.set_global("selectionY", Value::Int(point.1));
    }
}

impl App {
    /// The destination's upkeep (FUN_00281240). A one-shot race that has just started becomes it: its start writes the
    /// race start block (FUN_004C7A40), which the map's update finds again.
    pub fn track_nav_target(&mut self) {
        let started = self.game.cruise.as_mut().map_or(0, |cr| std::mem::take(&mut cr.new_target));
        if started != 0 && let Some(c) = &self.career && let Some(i) = c.kb.find_open(started) {
            let o = c.kb.open[i];
            self.game.nav_target = crate::nav_events::race_event(c, &self.game.strings, &o, crate::nav_events::hookman_position(self, &o));
        }
        let Some(e) = self.game.nav_target.as_mut() else {
            return;
        };
        if self.game.cruise_clock.is_some() {
            self.game.nav_target = None;
            return;
        }
        let Some(uid) = e.uid else { return };
        if self
            .career
            .as_ref()
            .and_then(|c| c.kb.find_open(uid))
            .is_none()
        {
            self.game.nav_target = None;
            return;
        }
        if e.kind == EventKind::Hookman {
            let pos = self
                .game
                .opponents
                .iter()
                .find(|o| o.hook.as_ref().is_some_and(|h| h.uid == uid))
                .and_then(|o| Some(o.car.pose(self.game.world.as_ref()?).w_axis.truncate()));
            if let Some(pos) = pos {
                e.pos = pos
            } else {
                self.game.nav_target = None
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav_events::tests::event;
    #[test]
    fn a_target_is_kept_by_its_race_or_its_place() {
        let target = Event { uid: Some(9), race: Some(2), ..event(EventKind::Hookman, glam::Vec3::ZERO) };
        let moved = Event { pos: glam::Vec3::X, kind: EventKind::City, ..target.clone() };
        assert!(same_destination(&moved, &target));
        assert!(!same_destination(&Event { uid: Some(10), ..target.clone() }, &target));
        assert!(!same_destination(&Event { race: Some(3), ..target.clone() }, &target));
        let garage = event(EventKind::Garage, glam::Vec3::ZERO);
        assert!(same_destination(&garage, &garage));
        assert!(!same_destination(&Event { pos: glam::Vec3::X, ..garage.clone() }, &garage));
    }

    #[test]
    fn another_city_and_a_wrong_car_only_give_a_notice() {
        let e = Event { class: 3, ..event(EventKind::Tournament, glam::Vec3::ZERO) };
        assert_eq!(prompt(0, 1, &e, Some((1, 3))), ("Change city to race?", true));
        assert_eq!(prompt(1, 1, &e, Some((1, 2))), ("Change car in garage?", true));
        assert_eq!(prompt(1, 1, &e, Some((1, 3))), ("Set race as destination?", false));
        let garage = event(EventKind::Garage, glam::Vec3::ZERO);
        assert_eq!(prompt(1, 1, &garage, None), ("Set garage as destination?", false));
    }

    #[test]
    fn browse_wraps_without_invalid_indices() {
        assert_eq!(cycle(0, 3, true), 2);
        assert_eq!(cycle(2, 3, false), 0);
        assert_eq!(cycle(0, 0, true), 0);
        assert_eq!(cycle(0, 1, false), 0);
    }
}

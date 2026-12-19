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
    challenge: Option<(u16, bool)>,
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

fn same_destination(e: &Event, target: &Event) -> bool {
    match target.uid {
        Some(uid) => e.uid == Some(uid) && e.race == target.race,
        None => {
            e.uid.is_none() && e.kind == target.kind && e.pos == target.pos && e.name == target.name
        }
    }
}

fn restored_index(list: &[Event], target: &Event) -> usize {
    list.iter()
        .position(|e| same_destination(e, target))
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Travel,
    Garage,
    Target,
}

fn action(home: usize, city: usize, e: &Event, car: Option<(i32, i32)>) -> Action {
    if home != city {
        Action::Travel
    } else if !e.fits(car) {
        Action::Garage
    } else {
        Action::Target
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
                m.challenge = Some((h.uid, hooks.followed.is_some()));
                return m;
            }
        }
        m.lists[home] = nav_events::collect(app);
        if let Some(target) = &app.game.nav_target {
            m.selected[home] = restored_index(&m.lists[home], target);
        }
        if home != 3 {
            if let Some(c) = &app.career {
                for city in 0..3 {
                    if city == home {
                        continue;
                    }
                    m.locked[city] =
                        !career::city_unlocked(&c.u, &c.kb.p, city, app.game.cheats.unlock);
                    if !m.locked[city] {
                        m.lists[city] = nav_events::other_city(app, city)
                    }
                }
            }
        }
        m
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
            "action": event.map(|e| format!("{:?}", action(self.menu.home, self.city, e, self.menu.car))),
            "panel": self.n.show_race, "clips": self.menu.clips.len(),
            "clip": self.menu.clips.get(self.menu.clip).map(|c| &c.name),
        })
    }

    pub fn refresh_panel(&mut self, app: &App) {
        let Some(c) = &app.career else { return };
        let strings = &app.game.strings;
        if self.n.mask == navsys::RACE {
            self.n.race_panel(&mut self.player, c, strings, None);
            return;
        }
        let city = strings.get(fecam::CITIES[self.city]);
        self.n.set_text(26, city);
        self.player.set_global("txt_city", Value::Str(city.into()));
        if let Some((uid, following)) = self.menu.challenge {
            self.n
                .challenge_panel(&mut self.player, c, strings, uid, following);
            return;
        }
        let locked = self.menu.locked[self.city];
        self.menu.illustration = self.menu.event(self.city).map(|e| {
            let image = match e.kind {
                EventKind::Garage => "garage",
                EventKind::Mover => "movers",
                EventKind::Tournament => "race_tournament",
                EventKind::Club => match e.class {
                    0 => "race_culture",
                    1 => "race_suv",
                    2 => "race_highend",
                    3 => "race_luxury",
                    4 => "race_muscle",
                    5 => "race_chopper",
                    6 => "race_sportbike",
                    _ => "cityrace",
                },
                _ => match e
                    .race
                    .and_then(|r| c.t.recs.get(self.city)?.get(r as usize))
                {
                    Some(r) => match r.race_type {
                        4 => "race_unordered",
                        5 | 6 | 8 | 9 => "race_time",
                        7 if r.laps > 1 => "race_circuit",
                        7 | 22 => "race_ordered",
                        18 => "race_frenzy",
                        21 => "race_autocross",
                        _ => "cityrace",
                    },
                    None => "cityrace",
                },
            };
            format!("navsys_illustration_{image}")
        });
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
            self.n.event_panel(&mut self.player, c, strings, e);
            let choice = action(self.menu.home, self.city, e, vehicle(app));
            let prompt = match choice {
                Action::Travel => Some("Change city to race?"),
                Action::Garage => Some("Change car in garage?"),
                Action::Target => None,
            };
            self.n.route_panel(&mut self.player, strings, e, prompt);
            log::info!("navsys action {choice:?}");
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
    pub fn panel_image(&self) -> Option<(&'static str, String)> {
        if self.n.box_on == 0 {
            return None;
        }
        match self.n.show_race {
            1 => Some(("raceDesc", self.menu.illustration.clone()?)),
            2 => Some((
                "movieDesc",
                self.menu.clips.get(self.menu.clip)?.texture.clone(),
            )),
            _ => None,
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
            self.refresh_panel(app);
        } else if city != 3 && matches!(pressed & 12, 4 | 8) && pad & 12 != 12 {
            self.city = cycle(city, 3, pressed & 4 != 0);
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
        match action(self.menu.home, self.city, e, vehicle(app)) {
            Action::Travel => {
                if self.city >= 3
                    || self.menu.home >= 3
                    || !career::city_unlocked(&c.u, &c.kb.p, self.city, app.game.cheats.unlock)
                {
                    return false;
                }
                log::info!("navsys travel to {} for {}", self.city, e.name);
                let Some(mover) = self.menu.lists[self.menu.home]
                    .iter()
                    .find(|x| x.kind == EventKind::Mover)
                else {
                    return false;
                };
                app.game.nav_route = Some((self.city, e.clone()));
                app.game.nav_target = Some(mover.clone());
            }
            Action::Garage => {
                let Some(garage) = self.menu.lists[self.menu.home]
                    .iter()
                    .find(|x| x.kind == EventKind::Garage)
                else {
                    return false;
                };
                app.game.nav_route = Some((self.city, e.clone()));
                app.game.nav_target = Some(garage.clone());
            }
            Action::Target => {
                log::info!("navsys destination {} {:?}", e.name, e.pos);
                app.game.nav_route = None;
                app.game.nav_target = Some(e.clone());
            }
        }
        true
    }
    pub fn draw_destinations(
        &mut self,
        hd: &hud::Hud,
        input: &hud::HudInput,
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
            self.menu.selected[self.city],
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
    /// Resolve against the new cruise, never against coordinates from the preview.
    pub fn arrive_at_destination(&mut self) {
        if self.nav_transfer.is_none()
            || self.game.cruise.is_none()
            || self.game.garage
            || self.loading.is_some()
            || self.movie.is_some()
            || self.game.cruise_clock.is_some()
        {
            return;
        }
        let Some((city, target)) = self.nav_transfer.take() else {
            return;
        };
        if self.game.city_id as usize != city {
            return;
        }
        let events = nav_events::collect(self);
        let Some(e) = events.into_iter().find(|e| same_destination(e, &target)) else {
            log::info!("navsys offer expired: {}", target.name);
            return;
        };
        if action(city, city, &e, vehicle(self)) == Action::Target {
            log::info!(
                "navsys arrived in {city}, destination {} {:?}",
                e.name,
                e.pos
            );
            self.game.nav_target = Some(e);
        } else {
            log::info!("navsys vehicle incompatible with {}", e.name);
            self.game.nav_target = nav_events::collect(self)
                .into_iter()
                .find(|x| x.kind == EventKind::Garage);
            self.game.nav_route = Some((city, e));
        }
    }

    pub fn track_nav_target(&mut self) {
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
    #[test]
    fn selection_follows_a_moving_uid_and_distinguishes_static_locations() {
        let mut target = Event {
            uid: Some(9),
            pos: glam::Vec3::ZERO,
            name: String::new(),
            prize: None,
            race: None,
            group: crate::tasks::ANY_GROUP,
            class: crate::tasks::ANY_CLASS,
            kind: EventKind::Hookman,
        };
        let mut other = target.clone();
        other.uid = Some(10);
        let mut moved = target.clone();
        moved.pos = glam::Vec3::X;
        assert_eq!(restored_index(&[other, moved.clone()], &target), 1);
        assert_eq!(restored_index(&[], &target), 0);
        for e in [&mut moved, &mut target] {
            e.uid = None;
            e.kind = EventKind::Tournament;
        }
        assert_eq!(restored_index(&[moved, target.clone()], &target), 1);
    }
    #[test]
    fn routes_prioritise_movers_then_garage_then_the_event() {
        let mut e = Event {
            uid: None,
            pos: glam::Vec3::ZERO,
            name: "cup".into(),
            prize: None,
            race: None,
            group: 1,
            class: 3,
            kind: EventKind::Tournament,
        };
        assert_eq!(action(0, 1, &e, None), Action::Travel);
        assert_eq!(action(1, 1, &e, Some((0, 3))), Action::Garage);
        assert_eq!(action(1, 1, &e, Some((1, 0))), Action::Garage);
        assert_eq!(action(1, 1, &e, Some((1, 3))), Action::Target);
        let mut other = e.clone();
        other.name = "other".into();
        assert!(!same_destination(&other, &e));
        e.class = crate::tasks::ANY_CLASS;
        e.group = crate::tasks::ANY_GROUP;
        assert_eq!(action(1, 1, &e, None), Action::Target);
        e.uid = Some(4);
        e.race = Some(20);
        e.kind = EventKind::City;
        let mut arrived = e.clone();
        arrived.kind = EventKind::Hookman;
        arrived.pos = glam::Vec3::X;
        assert!(same_destination(&e, &arrived));
        arrived.race = Some(30);
        assert!(!same_destination(&e, &arrived));
    }

    #[test]
    fn browse_wraps_without_invalid_indices() {
        assert_eq!(cycle(0, 3, true), 2);
        assert_eq!(cycle(2, 3, false), 0);
        assert_eq!(cycle(0, 0, true), 0);
        assert_eq!(cycle(0, 1, false), 0);
    }
}

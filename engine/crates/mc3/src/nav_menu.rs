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

fn restored_index(list: &[Event], target: &Event) -> usize {
    list.iter()
        .position(|e| {
            e.kind == target.kind && e.uid == target.uid && (e.uid.is_some() || e.pos == target.pos)
        })
        .unwrap_or(0)
}

impl Menu {
    pub fn new(app: &App, home: usize, mask: u32) -> Self {
        let mut m = Self {
            home,
            challenge: None,
            lists: Default::default(),
            selected: [0; 4],
            locked: [false; 4],
        };
        if mask != navsys::CRUISE {
            return m;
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
        self.player
            .set_global("CityLocked", Value::Int(locked as i32));
        self.n.destination_enabled(
            &mut self.player,
            self.city == self.menu.home && self.menu.event(self.city).is_some(),
        );
        self.n.show_triangle = self.menu.event(self.city).is_some() as i32;
        self.player
            .set_global("ShowTriangle", Value::Int(self.n.show_triangle));
        if let Some(e) = self.menu.event(self.city) {
            self.n.event_panel(&mut self.player, c, strings, e);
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
    pub fn menu_input(&mut self, app: &App, mut pad: u32, pressed: u32) -> u32 {
        if self.n.mask != navsys::CRUISE || self.menu.challenge.is_some() {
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
        // Other cities are browse-only until the change-city confirmation is wired.
        if self.city != self.menu.home || self.menu.event(self.city).is_none() {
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
        if self.n.mask != navsys::CRUISE || self.n.set_as_target != 1 || self.city != self.menu.home
        {
            return false;
        }
        let Some(e) = self.menu.event(self.city) else {
            return false;
        };
        log::info!("navsys destination {} {:?}", e.name, e.pos);
        app.game.nav_target = Some(e.clone());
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
    fn browse_wraps_without_invalid_indices() {
        assert_eq!(cycle(0, 3, true), 2);
        assert_eq!(cycle(2, 3, false), 0);
        assert_eq!(cycle(0, 0, true), 0);
        assert_eq!(cycle(0, 1, false), 0);
    }
}

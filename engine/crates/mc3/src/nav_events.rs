//! The career map's selection lists (FUN_002A33F0, one per city; frontend.md "Career map (navsys)").
use crate::{App, career, career_root::Career, kb::OpenRace, strings::Strings, tasks::{ANY_CLASS, ANY_GROUP}};
use glam::Vec3;
use std::path::Path;

/// The record's type +0x30: a club race's is its class (0..6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// 0xE.
    Garage,
    /// 10, or 11 in Tokyo before `TokyoRacesComplete`.
    City,
    TokyoCity,
    Club,
    /// 0xD.
    Tournament,
    /// 9, then replaced by the hookman's image index (FUN_002A48D8).
    Hookman,
    /// 0xF.
    Mover,
}

/// A 0x48-byte record of the list (FUN_00270CA0 for an open race, FUN_00270DF0 for a map location).
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Open race identity (+0x0A is its index there), kept across list rebuilds. None for a map location.
    pub uid: Option<u16>,
    pub race: Option<i16>,
    /// +0x10: world metres.
    pub pos: Vec3,
    /// A hookman race's map triangle (FUN_00280648): the +Z row (x, z) of his car, or before he is out of the race's
    /// start turned by FUN_00280600 (x − z / 2 degrees). None: no triangle.
    pub heading: Option<(f32, f32)>,
    /// +0x00.
    pub name: String,
    /// +0x04: the hookman's text, and his name in the city's table.
    pub hookman: Option<(String, String)>,
    /// +0x34 (None: no prize line) and the rewards' texts +0x38 / +0x3C.
    pub prize: Option<i32>,
    pub rewards: [Option<String>; 2],
    pub kind: EventKind,
    /// +0x33 / +0x32, `ANY_GROUP` / `ANY_CLASS` for the game's −1.
    pub group: i32,
    pub class: i32,
    /// The race type's string id (FUN_00270A98 → FUN_0033EBD0) and the description (FUN_00270700, or the location's).
    pub type_label: Option<&'static str>,
    pub description: String,
}

impl Event {
    /// FUN_0026F8B8: a class is compared alone, a group only without one.
    pub fn fits(&self, car: Option<(i32, i32)>) -> bool {
        let (group, class) = car.unwrap_or((-1, -1));
        if self.class != ANY_CLASS { self.class == class } else { self.group == ANY_GROUP || self.group == group }
    }

    /// The map screen's +0x270: the index into `tune/hud/raceinfotextures.txt` (a restricted tournament takes its
    /// class's), or the hookman's texture (`tune/hud/hookmanImageMap.txt`, FUN_0028D7B8).
    pub fn image(&self, tune: &Path) -> Option<String> {
        let index = match self.kind {
            EventKind::Hookman => {
                let (_, id) = self.hookman.as_ref()?;
                return hookman_image(&mc3_assets::fs::read_to_string(tune.join("hud/hookmanImageMap.txt")).ok()?, id);
            }
            EventKind::Club | EventKind::Tournament if (0..7).contains(&self.class) => self.class as usize,
            EventKind::Club => return None,
            EventKind::City => 10,
            EventKind::TokyoCity => 11,
            EventKind::Tournament => 13,
            EventKind::Garage => 14,
            EventKind::Mover => 15,
        };
        let list = mc3_assets::fs::read_to_string(tune.join("hud/raceinfotextures.txt")).ok()?;
        list.split_whitespace().nth(4 + index).map(str::to_ascii_lowercase)
    }
}

/// FUN_0028D5D0's entries: `ImageEntry <texture> <k> <name>…`, the first whose names hold `id` (FUN_00432EC8).
fn hookman_image(text: &str, id: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let mut w = l.split_whitespace();
        if w.next()? != "ImageEntry" {
            return None;
        }
        let texture = w.next()?;
        w.skip(1).any(|n| n == id).then(|| texture.to_ascii_lowercase())
    })
}

fn prize(value: f32) -> Option<i32> {
    (value.is_finite() && value >= 0.).then_some(value as i32)
}

/// FUN_00270700: the description's string id. The game repeats the one id instead of counting down, so a missing one
/// stays missing.
fn description_id(c: &Career, o: &OpenRace, tokyo: bool) -> String {
    let city = o.r.city as usize;
    if let Some(name) = c.t.hookmen.get(city).and_then(|l| l.get(o.r.hookman as usize)) {
        let beaten = c.kb.find_hookman(o.r.city as i32, o.r.hookman as i16).map_or(0, |k| c.kb.p.hookman_progress[k].2 as i32);
        format!("{name}_desc_{beaten}")
    } else if let Some(class) = crate::hud::VEHICLE_CLASSES.get(o.r.side_quest as usize) {
        let beaten: i32 = c.kb.p.side_quest_wins[o.r.side_quest as usize].iter().map(|&n| n as i32).sum();
        format!("sidequest_{class}_desc_{beaten}")
    } else {
        format!("{}_race_desc_{}", if tokyo { "tokyo" } else { "filler" }, o.r.uid % 5)
    }
}

/// FUN_002A3830's record of an open race, at `live` with its hookman shown (FUN_00270F68) or at its start.
pub fn race_event(c: &Career, strings: &Strings, o: &OpenRace, live: Option<(Vec3, (f32, f32))>) -> Option<Event> {
    let (city, race) = (o.r.city as usize, o.r.race as usize);
    let rec = c.t.recs.get(city)?.get(race)?;
    let name = c.t.races.get(city)?.get(race)?;
    let tokyo = city == 3
        && !c.t.generic("TokyoRacesComplete").is_some_and(|id| c.u.is_unlocked(&c.kb.p, career::Kind::Builtin(career::reward::GENERIC), id, false));
    let club = o.r.side_quest >= 0;
    let hookman = live.filter(|_| !club).and_then(|_| c.t.hookmen.get(city)?.get(o.r.hookman as usize));
    let start = Vec3::from_array(rec.start);
    let pos = live.filter(|_| !club).map_or(start, |(p, _)| p);
    let heading = (!club && 0 <= o.r.hookman).then(|| live.map_or_else(|| start_heading(start), |(_, h)| h));
    pos.is_finite().then(|| Event {
        uid: Some(o.r.uid),
        race: Some(o.r.race),
        pos,
        heading,
        name: strings.lookup(&format!("CM_{name}")).unwrap_or_else(|| strings.get(name)).to_owned(),
        hookman: hookman.map(|id| (strings.get(id).to_owned(), id.clone())),
        prize: prize(o.prize),
        rewards: [None, None],
        kind: if club {
            EventKind::Club
        } else if hookman.is_some() {
            EventKind::Hookman
        } else if tokyo {
            EventKind::TokyoCity
        } else {
            EventKind::City
        },
        group: ANY_GROUP,
        class: if club { o.r.side_quest as i32 } else { ANY_CLASS },
        type_label: crate::frontend::race_type_label(rec.race_type, rec.laps == 1),
        description: strings.lookup(&description_id(c, o, tokyo)).unwrap_or_default().to_owned(),
    })
}

/// FUN_00280600 / FUN_0023F7B8: a waiting hookman's triangle turns by (x − z / 2) degrees of the race's start; the
/// matrix's +Z row is (sin a, cos a).
fn start_heading(p: Vec3) -> (f32, f32) {
    let a = (p.x - p.z * 0.5) * 0.01745328;
    (a.sin(), a.cos())
}

/// FUN_00270F68: where a hookman race's record stands. In the session's city his car, unless another challenge runs
/// while he idles (FUN_003FE6B8) or he is not out (the race then shows as a city race at its start); in another city
/// the race's start.
pub fn hookman_position(app: &App, o: &OpenRace) -> Option<(Vec3, (f32, f32))> {
    let c = app.career.as_ref()?;
    let game = &app.game;
    if o.r.hookman < 0 {
        return None;
    }
    if o.r.city as u16 != game.city_id {
        return c.t.recs.get(o.r.city as usize)?.get(o.r.race as usize).map(|r| (Vec3::from_array(r.start), start_heading(Vec3::from_array(r.start))));
    }
    let world = game.world.as_ref()?;
    let busy = game.hookmen.followed.is_some() || game.hookmen.raced.is_some();
    game.opponents
        .iter()
        .filter(|a| a.local.is_none() && !a.car.ghost)
        .find(|a| a.hook.as_ref().is_some_and(|h| h.uid == o.r.uid && !(busy && h.state == 0)))
        .map(|a| {
            let m = a.car.pose(world);
            (m.w_axis.truncate(), (m.z_axis.x, m.z_axis.z))
        })
}

/// FUN_002A4368 / FUN_002A33F0's +0x20 (625): another class's race is left out within 25 m of a record.
const APART: f32 = 625.0;

/// FUN_002A3830's second part: the other classes' races in turns (the first of each class, then the second, …), each
/// unless a record already stands within 25 m.
fn add_other_classes(events: &mut Vec<Event>, mut classes: [Vec<Event>; 7]) {
    let longest = classes.iter().map(Vec::len).max().unwrap_or(0);
    for _ in 0..longest {
        for list in &mut classes {
            if list.is_empty() {
                continue;
            }
            let e = list.remove(0);
            if events.iter().all(|o| APART <= o.pos.distance_squared(e.pos)) {
                events.push(e);
            }
        }
    }
}

/// FUN_002A3FE8: by world x, then z.
fn sort(events: &mut [Event]) {
    events.sort_by(|a, b| a.pos.x.total_cmp(&b.pos.x).then(a.pos.z.total_cmp(&b.pos.z)));
}

/// FUN_002A3E90: the list of `city`: its map locations (FUN_002A3630), then its open races (FUN_002A3830): the city's
/// and hookmen's, the driven car's club races, and the other unlocked clubs' (FUN_004D4310) that stand apart.
pub fn collect(app: &App, city: usize) -> Vec<Event> {
    let game = &app.game;
    let Some(c) = app.career.as_ref() else { return Vec::new() };
    if !game.career_session || game.cruise.is_none() || game.cruise_clock.is_some() {
        return Vec::new();
    }
    let mut events = locations(app, c, city);
    let own = game.vehicle_id.and_then(|v| c.t.vehicle_recs.get(v as usize)).map_or(-1, |v| v.class);
    let mut classes: [Vec<Event>; 7] = Default::default();
    for o in c.kb.open.iter().filter(|o| o.r.city as usize == city) {
        let Some(e) = race_event(c, &game.strings, o, hookman_position(app, o)) else { continue };
        let class = o.r.side_quest as i32;
        if class < 0 || class == own {
            events.push(e);
        } else if let Some(list) = classes.get_mut(class as usize)
            && c.u.is_unlocked(&c.kb.p, career::Kind::Builtin(career::reward::SQ), class, true)
        {
            list.push(e);
        }
    }
    add_other_classes(&mut events, classes);
    sort(&mut events);
    events
}

/// The map locations: the garages and movers the map adds (FUN_00288EA0: San Diego's and Atlanta's
/// movers once Atlanta's `C` rule passes, Detroit's once its own does) and the
/// running tournaments (FUN_004A7400's record +0x78).
fn locations(app: &App, c: &Career, city: usize) -> Vec<Event> {
    let game = &app.game;
    let strings = &game.strings;
    let mut events = Vec::new();
    let add = |pos: Vec3, name: &str, description: &str, kind| Event {
        uid: None,
        race: None,
        pos,
        heading: None,
        name: strings.get(name).to_owned(),
        hookman: None,
        prize: None,
        rewards: [None, None],
        kind,
        group: ANY_GROUP,
        class: ANY_CLASS,
        type_label: None,
        description: strings.lookup(description).unwrap_or_default().to_owned(),
    };
    for (marker, def) in c.tasks.map_tournaments(&c.t, city) {
        let text = |id: &Option<String>| id.as_deref().map(|id| strings.get(id).to_owned());
        let rewards = [text(&def.reward), text(&def.reward2)];
        events.push(Event {
            // A zero prize shows only beside a reward.
            prize: prize(def.prize).filter(|&n| n != 0 || rewards[0].is_some()),
            rewards,
            group: def.group,
            class: def.class,
            type_label: Some("Tournament"),
            ..add(Vec3::from_array(marker), &def.name_short, &def.description, EventKind::Tournament)
        });
    }
    let tune = game.tune_dir.as_deref();
    let Some(name) = career::CITIES.get(city) else { return events };
    let (garage, mover) = LOCATIONS[city.min(3)];
    if let Some(pos) = crate::garage_position(tune, name) {
        events.push(add(pos, garage, &format!("{garage}_DESC"), EventKind::Garage));
    }
    let moves = career::city_rule(&c.u, &c.kb.p, city.max(1));
    if let Some((pos, mover)) = crate::map_location(tune, name, "moverPos").zip(mover).filter(|_| moves) {
        events.push(add(pos, mover, &format!("{mover}_DESC"), EventKind::Mover));
    }
    events.retain(|e| e.pos.is_finite());
    events
}

/// FUN_00289308's garage and mover names by city.
const LOCATIONS: [(&str, Option<&str>); 4] = [("GARAGE_SD", Some("MOVERS_SD")), ("GARAGE_ATL", Some("MOVERS_ATL")), ("GARAGE_DET", Some("MOVERS_DET")), ("GARAGE_TOKYO", None)];

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn event(kind: EventKind, pos: Vec3) -> Event {
        Event {
            uid: None, race: None, pos, heading: None, name: String::new(), hookman: None, prize: None, rewards: [None, None], kind,
            group: ANY_GROUP, class: ANY_CLASS, type_label: None, description: String::new(),
        }
    }

    #[test]
    fn prize_sentinel_is_not_a_zero_payout() {
        assert_eq!(prize(-1.), None);
        assert_eq!(prize(0.), Some(0));
        assert_eq!(prize(4500.5), Some(4500));
    }

    #[test]
    fn other_clubs_take_turns_stand_apart_and_the_list_goes_west_to_east() {
        let club = |class, x, z| Event { class, ..event(EventKind::Club, Vec3::new(x, 0.0, z)) };
        let mut events = vec![event(EventKind::Garage, Vec3::new(50.0, 0.0, 0.0))];
        let mut classes: [Vec<Event>; 7] = Default::default();
        // Class 0's second meets class 1's first, which comes before it; class 1's second meets the garage.
        classes[0] = vec![club(0, 200.0, 0.0), club(0, 10.0, 0.0)];
        classes[1] = vec![club(1, 0.0, 5.0), club(1, 60.0, 0.0), club(1, 200.0, -90.0)];
        add_other_classes(&mut events, classes);
        sort(&mut events);
        let got: Vec<_> = events.iter().map(|e| (e.class, e.pos.x, e.pos.z)).collect();
        assert_eq!(got, [(1, 0.0, 5.0), (ANY_CLASS, 50.0, 0.0), (1, 200.0, -90.0), (0, 200.0, 0.0)]);
    }

    #[test]
    fn a_class_restriction_hides_the_group() {
        let e = Event { class: 3, group: 1, ..event(EventKind::Tournament, Vec3::ZERO) };
        assert!(e.fits(Some((0, 3))) && !e.fits(Some((1, 2))));
        let e = Event { class: ANY_CLASS, ..e };
        assert!(e.fits(Some((1, 2))) && !e.fits(Some((0, 2))) && !e.fits(None));
    }

    #[test]
    fn a_waiting_hookman_turns_by_his_start() {
        let (x, z) = start_heading(Vec3::new(100.0, 0.0, 20.0));
        assert!((x - 90f32.to_radians().sin()).abs() < 1e-5 && (z - 90f32.to_radians().cos()).abs() < 1e-5);
    }

    #[test]
    fn a_hookman_finds_his_picture() {
        let map = "hookmen_count 2\nImageEntry\tTex_A\t2\tOne_1 One_2\nImageEntry\ttex_b\t1\tTwo_1\n";
        assert_eq!(hookman_image(map, "One_2").as_deref(), Some("tex_a"));
        assert_eq!(hookman_image(map, "Two_1").as_deref(), Some("tex_b"));
        assert_eq!(hookman_image(map, "2"), None);
    }
}

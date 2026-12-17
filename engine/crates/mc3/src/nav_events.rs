//! Current-city career nav destinations. Reuse live cruise eligibility rather than
//! inferring access from the presence of a race in the city's .loc file.
use crate::{App, career, cruise, kb::OpenRace, strings::Strings};
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Garage,
    City,
    Club,
    Tournament,
    Hookman,
    Mover,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Race identity survives list reordering. Garage and tournament tasks
    /// have no open-race UID.
    pub uid: Option<u16>,
    /// Game world metres. Project X/Z through the same map as the player.
    pub pos: Vec3,
    pub name: String,
    pub prize: Option<i32>,
    pub race: Option<i16>,
    pub kind: EventKind,
}

fn prize(value: f32) -> Option<i32> {
    (value.is_finite() && value >= 0.).then_some(value as i32)
}

fn race_event(
    t: &career::Tables,
    strings: &Strings,
    o: &OpenRace,
    pos: Vec3,
    moving: bool,
) -> Option<Event> {
    let r = &o.r;
    let city = r.city as usize;
    let race = t.races.get(city)?.get(r.race as usize)?;
    let id = format!("CM_{race}");
    let name = if moving {
        t.hookmen
            .get(city)?
            .get(r.hookman as usize)
            .map(|s| strings.get(s))
    } else {
        None
    }
    .or_else(|| strings.lookup(&id))
    .unwrap_or_else(|| strings.get(race));
    Some(Event {
        uid: Some(r.uid),
        pos,
        name: name.to_owned(),
        prize: prize(o.prize),
        race: Some(r.race),
        kind: if moving {
            EventKind::Hookman
        } else if r.side_quest >= 0 {
            EventKind::Club
        } else {
            EventKind::City
        },
    })
}

pub fn collect(app: &App) -> Vec<Event> {
    let game = &app.game;
    let mut events = Vec::new();
    let Some(c) = app.career.as_ref() else {
        return events;
    };
    if !game.career_session || game.cruise.is_none() || game.cruise_clock.is_some() {
        return events;
    }
    let city = game.city_id as usize;
    let strings = &game.strings;

    // FUN_003E8848 / FUN_003E91B8. Same class, hookman filter and start
    // positions as the world beacons, including a raced hookman's finish.
    let carried: Vec<_> = game
        .opponents
        .iter()
        .filter_map(|o| o.hook.as_ref().map(|h| h.hookman))
        .collect();
    let active = game.hookmen.followed.is_some() || game.hookmen.raced.is_some();
    let class = game
        .vehicle_id
        .and_then(|v| c.t.vehicle_recs.get(v as usize))
        .map_or(-1, |r| r.class);
    let starts: Vec<_> =
        c.t.recs
            .get(city)
            .map(|l| l.iter().map(|r| r.start).collect())
            .unwrap_or_default();
    for offer in cruise::offers(
        &c.kb.open,
        city as i8,
        class,
        &starts,
        &carried,
        active,
        game.hookmen.raced,
    ) {
        if let Some(i) = c.kb.find_open(offer.uid) {
            events.extend(race_event(&c.t, strings, &c.kb.open[i], offer.start, false));
        }
    }
    // FUN_003E8D98: the label belongs to the moving challenge car, not the
    // start beacon the player may be asked to follow it to.
    if let Some(world) = &game.world {
        for opponent in game
            .opponents
            .iter()
            .filter(|o| o.local.is_none() && !o.car.ghost)
        {
            let Some(h) = opponent.hook.as_ref().filter(|h| h.state == 0) else {
                continue;
            };
            let Some(i) = c.kb.find_open(h.uid) else {
                continue;
            };
            let o = &c.kb.open[i];
            if o.r.city as usize != city || events.iter().any(|e| e.uid == Some(h.uid)) {
                continue;
            }
            events.extend(race_event(
                &c.t,
                strings,
                o,
                opponent.car.pose(world).w_axis.truncate(),
                true,
            ));
        }
    }
    // FUN_004A84D0: only the running tasks with active start markers.
    for tour in c.tasks.cruise_labels(game.hookmen.busy(&app.hook_views())) {
        events.push(Event {
            uid: None,
            pos: Vec3::from_array(tour.marker),
            name: strings.get(&tour.name_long).to_owned(),
            prize: prize(tour.prize),
            race: None,
            kind: EventKind::Tournament,
        });
    }
    if let Some(pos) = career::CITIES
        .get(city)
        .and_then(|name| crate::garage_position(game.tune_dir.as_deref(), name))
    {
        events.push(Event {
            uid: None,
            pos,
            name: strings.get("NVGarage").to_owned(),
            prize: None,
            race: None,
            kind: EventKind::Garage,
        });
    }
    if let Some(pos) = career::CITIES
        .get(city)
        .and_then(|name| crate::map_location(game.tune_dir.as_deref(), name, "moverPos"))
    {
        events.push(Event {
            uid: None,
            pos,
            name: strings.get("Movers").to_owned(),
            prize: None,
            race: None,
            kind: EventKind::Mover,
        });
    }
    events.retain(|e| e.pos.is_finite());
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prize_sentinel_is_not_a_zero_payout() {
        assert_eq!(prize(-1.), None);
        assert_eq!(prize(0.), Some(0));
        assert_eq!(prize(4500.5), Some(4500));
    }
}

/// Preview only. Do not pretend that off-city hookmen are live.
pub fn other_city(app: &App, city: usize) -> Vec<Event> {
    let mut events = Vec::new();
    let Some(c) = &app.career else { return events };
    for o in &c.kb.open {
        if o.r.city as usize != city {
            continue;
        }
        let Some(rec) =
            c.t.recs
                .get(city)
                .and_then(|list| list.get(o.r.race as usize))
        else {
            continue;
        };
        let pos = Vec3::from_array(rec.start);
        if pos.is_finite() {
            events.extend(race_event(&c.t, &app.game.strings, o, pos, false));
        }
    }
    if let Some(pos) = career::CITIES
        .get(city)
        .and_then(|name| crate::garage_position(app.game.tune_dir.as_deref(), name))
    {
        events.push(Event {
            uid: None,
            pos,
            name: app.game.strings.get("NVGarage").to_owned(),
            prize: None,
            race: None,
            kind: EventKind::Garage,
        });
    }
    events
}

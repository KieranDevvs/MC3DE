//! The career root (X-13; progress.md "Career root"): DAT_00619E00 (FUN_004BF5A0, 100 bytes, vtable 0x633E00) with
//! its knowledge base +0x0C (`kb`, owning the unlocker and the task manager), the flow +0x10 (`flow`, with the
//! dynamic difficulty +0x1C, the side quests +0x20, the fillers +0x24 and the cruise conditions +0x28), the prize
//! money +0x14 (`career::Rewards`) and the race mediator +0x18. This is the career a front end drives: `reset`
//! (FUN_004BF768), `update` (FUN_004BFB88), `event` (FUN_004BFD60), `race_picked` (FUN_004C0010), `movie_done`
//! (FUN_004C0078) and `leave` (FUN_004C00D0); what the root asks of the race session and the menus comes out of
//! `out`.

use crate::career::{self, Conditions, Rewards, Tables, Unlocker};
use crate::flow::Flow;
use crate::kb::Kb;
use crate::stats::{Mode, Value};
use crate::taskmgr::{Ctx, Effect, Root, TaskMgr, World};

/// The career.
pub struct Career {
    pub t: Tables,
    pub u: Unlocker,
    pub rewards: Rewards,
    pub kb: Kb,
    pub flow: Flow,
    pub conditions: Conditions,
    pub tasks: TaskMgr,
    pub root: Root,
    pub world: World,
    /// +0x58 / +0x5C / +0x60: the career, Tokyo and overall percentages (FUN_004C0C80).
    pub percent: [f32; 3],
    /// What the root asks of the race session and the menus (the effects past the career's own part).
    pub out: Vec<Effect>,
}

impl Career {
    /// The career's data from a tune directory, reset with the seed (the game's is a clock, DAT_0070E524 · 1000).
    pub fn load(tune_dir: &std::path::Path, seed: i32) -> anyhow::Result<Career> {
        let (t, u) = career::load(tune_dir)?;
        let progress = tune_dir.join("progress");
        let tune = |n: &str| mc3_assets::tune::Tune::load(progress.join(n)).ok();
        let rw = tune("tune.rewards").ok_or_else(|| anyhow::anyhow!("tune.rewards"))?;
        let defs = mc3_assets::overlay::read_to_string(&progress.join("definitions.rewards"))?;
        let rewards = Rewards::load(&rw, &defs)?;
        let kbt = tune("tune.knowledgebase");
        let money = kbt.as_ref().map_or(30000, |k| k.i32("MoneyAtCareerStart", 30000));
        let tokyo = kbt.as_ref().map_or(34, |k| k.i32("NumTokyoRaces", 34));
        let mut kb = Kb::new(&t, money, tokyo, seed);
        let flow = Flow::load(tune_dir, &mut kb);
        let conditions = Conditions::new(tune("tune.conditions").as_ref());
        let tasks = TaskMgr::new(&t, &u, &progress.join("taskdata"));
        let mut c = Career { t, u, rewards, kb, flow, conditions, tasks, root: Root::default(), world: World::default(), percent: [0.0; 3], out: Vec::new() };
        c.reset(seed);
        Ok(c)
    }

    fn ctx(&mut self) -> (Ctx<'_>, &mut TaskMgr) {
        (Ctx { root: &mut self.root, kb: &mut self.kb, t: &self.t, u: &self.u, rewards: &self.rewards, world: self.world }, &mut self.tasks)
    }

    /// FUN_004BF768: a new career: the root's state cleared, the knowledge base (with the unlocker's and the task
    /// manager's resets) and the flow (with the conditions') reset, the percentages zeroed and the career's
    /// statistics seeded.
    pub fn reset(&mut self, seed: i32) {
        self.root.changed = false;
        self.root.left_state = 0;
        self.root.reset();
        self.kb.reset(&self.t, seed);
        self.tasks.reset();
        self.tasks.sync(&mut self.kb);
        self.flow.reset(&mut self.kb);
        let defs = self.conditions.defs;
        self.conditions = Conditions { defs, time: 1, weather: 0, spent: 0, allocated: 3, advance: false };
        self.percent = [0.0; 3];
        self.cars_stat();
        let s = &mut self.kb.stats;
        for k in ["kWIN", "k2ND", "k3RD", "kTRS"] {
            s.record_id(k, 0, Mode::SetOnce, Value::Int(0));
        }
        s.record("k$CE", Mode::SetOnce, Value::Int(0));
        s.record("kTOU", Mode::SetOnce, Value::Int(0));
        for k in ["k%AG", "k%AF", "k%AE"] {
            s.record(k, Mode::SetOnce, Value::Float(0.0));
        }
        self.out.clear();
    }

    /// FUN_004BFB88 and the effects of what it ran.
    pub fn update(&mut self) {
        let (mut c, tasks) = self.ctx();
        tasks.update(&mut c);
        self.effects();
    }

    /// The career's part of the root's requests; the rest goes to `out`.
    fn effects(&mut self) {
        let effects = std::mem::take(&mut self.root.effects);
        for e in effects {
            match &e {
                // FUN_004C0270's career part: the flow generates at the first career order (or in Tokyo before any
                // Tokyo win), the fillers follow the player's car (FUN_004C3438), the offered races get their
                // prizes (FUN_004CE620) and the conditions advance (FUN_004C14F8).
                Effect::Cruise(city) => {
                    if self.kb.p.career_order == self.kb.first_order() || (*city == 3 && career::tokyo_progress(&self.kb.p) == 0) {
                        self.flow.generate(&self.t, &self.u, &mut self.kb);
                    }
                    if self.flow.refresh_fillers(&self.t, &mut self.kb, self.world.vehicle, self.world.perf) {
                        self.root.changed = true;
                    }
                    crate::taskmgr::rewards_walk(&self.rewards, &self.u, &mut self.kb);
                    self.conditions.apply(&self.u, &self.kb.p, &mut self.kb.seed);
                }
                // FUN_004C03B0's career part: the conditions advance (FUN_004C14F8).
                Effect::Race(_) => self.conditions.apply(&self.u, &self.kb.p, &mut self.kb.seed),
                Effect::ConditionsTrigger => {
                    self.conditions.trigger();
                    continue;
                }
                _ => {}
            }
            self.out.push(e);
        }
        self.tasks.sync(&mut self.kb);
    }

    /// FUN_004C00D0: the career leaves for a front end (the root's state kept in +0x24, then cleared,
    /// FUN_004C08D8); the front end's screen for that state is the caller's.
    pub fn leave(&mut self) {
        self.root.left_state = self.root.state;
        self.root.clear();
    }

    /// FUN_004C0010: the player picked a race (state 4 with its uid, the career changed, the tasks told).
    pub fn race_picked(&mut self, uid: u16) {
        self.root.state = 4;
        self.root.set_uid(&self.kb, uid);
        self.root.changed = true;
        // FUN_004D3730 → vt+0x34: no class acts on it (every vtable has the base's FUN_005DE3D0).
        self.cars_stat();
    }

    /// FUN_004C0078: a movie the root ran is over: the current city cruised (state 3), the tasks told.
    pub fn movie_done(&mut self) {
        let city = self.kb.city;
        self.root.set_city(city);
        self.root.state = 3;
        let (mut c, tasks) = self.ctx();
        tasks.movie_done(&mut c);
        self.effects();
    }

    /// FUN_004BFD60 (career mode, DAT_00619B00 = 2): a front end's event after the root left (`leave`): 5 the city
    /// menu, 6 the garage; after a race 1..3 run it again and 0 / 4 back to cruising (the career changed). The
    /// tasks are told; a race won (0) is booked (FUN_004C06B8) and the flow generates (FUN_004C3D48) unless the menu
    /// holds the root, and the conditions' advance is triggered. `score` is the race's score object (root +0x1C, set by
    /// FUN_004C01F8 from the race session FUN_003D2CF0) given the event: its vt+0x38 value adds to the current
    /// race's `RetryScore` once per race.
    pub fn event(&mut self, e: i32, score: Option<f32>) {
        let left = self.root.left_state;
        let prev = self.root.last_event;
        self.root.last_event = e;
        if left == 4 && prev == -1 && let Some(s) = score && let Some(i) = self.kb.current_index() {
            self.kb.open[i].r.retry_score += s;
        }
        match e {
            5 => self.root.state = 1,
            6 => self.root.state = 7,
            _ if left == 4 => {
                if (1..=3).contains(&e) {
                    self.root.state = 4;
                    let uid = self.kb.current;
                    self.root.set_uid(&self.kb, uid);
                } else {
                    self.root.state = 3;
                    let city = self.kb.city;
                    self.root.set_city(city);
                    self.root.uid = 0;
                    self.root.changed = true;
                }
            }
            _ => {}
        }
        {
            let (mut c, tasks) = self.ctx();
            tasks.event(&mut c, e);
        }
        if !self.root.menu_hold && left == 4 && self.root.last_event == 0 {
            self.race_done();
            self.flow.generate(&self.t, &self.u, &mut self.kb);
        }
        if left == 4 && self.root.last_event == 0 {
            self.conditions.trigger();
        }
        self.effects();
        self.percentages();
        let s = &mut self.kb.stats;
        s.record("k%AG", Mode::Max, Value::Float(self.percent[0]));
        s.record("k%AF", Mode::Max, Value::Float(self.percent[1]));
        s.record("k%AE", Mode::Max, Value::Float(self.percent[2]));
        self.cars_stat();
    }

    /// FUN_004C06B8: the current race won: its hookman's progress (the hookman beaten at its race count), a side
    /// quest's win (FUN_004D1010) or a filler's (FUN_004C35F0: the city's filler wins up), the record run as won
    /// (FUN_004C8478), and a side quest's class's offered races set up again (FUN_004D12F8).
    pub fn race_done(&mut self) {
        let Some(i) = self.kb.find_open(self.kb.current) else { return };
        let o = self.kb.open[i];
        let r = o.r;
        if r.hookman != -1 && let Some(h) = self.kb.find_hookman(r.city as i32, r.hookman as i16) {
            let n = self.kb.p.hookman_progress[h].2.wrapping_add(1);
            self.kb.p.hookman_progress[h].2 = n;
            let need = self.t.hook_recs.get(r.city as usize).and_then(|c| c.get(r.hookman as usize)).map_or(-1, |h| h.num_races);
            if n == need {
                self.kb.beat_hookman(h);
            }
        }
        let mut class = -1i8;
        if r.side_quest < 0 {
            if o.is_filler() {
                let c = r.city as usize;
                let n = self.kb.filler_won(c) + 1;
                self.kb.set_filler_won(c, n);
            }
        } else {
            self.flow.side_quests.won(&mut self.kb, r.city as usize, r.side_quest as usize, o.career_order);
            class = r.side_quest;
        }
        self.kb.finish(i, true, true);
        if 0 <= class {
            crate::flow::SideQuests::invalidate(&mut self.kb, class);
        }
        self.tasks.sync(&mut self.kb);
    }

    /// FUN_004C0CF0: (done, total) of the career: the first three cities' hookmen's races (beaten, or the races won
    /// so far), the side quests' races, two per `Tournament` and one for `CareerStart`.
    pub fn career_progress(&self) -> (f32, f32) {
        let tasks = &self.tasks;
        let tour = tasks.type_id("Tournament");
        let n_tour = tour.map_or(0, |ty| tasks.instances.iter().filter(|i| i.0 == ty).count()) as f32;
        let won_tour = tour.map_or(0, |ty| tasks.retired_count(ty)) as f32;
        let start = tasks.type_id("CareerStart").and_then(|ty| tasks.instance(ty, "CareerStart").map(|i| tasks.condition(ty, i))).unwrap_or(false);
        let (mut sq_total, mut sq_won) = (0, 0);
        for class in 0..7 {
            sq_total += self.flow.side_quests.class_total(class);
            sq_won += self.flow.side_quests.class_beaten(&self.kb, class);
        }
        let (mut hk_total, mut hk_done) = (0, 0);
        for city in 0..3 {
            for (h, rec) in self.t.hook_recs.get(city).into_iter().flatten().enumerate() {
                let n = rec.num_races as i32;
                hk_total += n;
                if self.kb.p.hookmen_beaten[city][h.min(9)] {
                    hk_done += n;
                } else if let Some(k) = self.kb.find_hookman(city as i32, h as i16) {
                    hk_done += self.kb.p.hookman_progress[k].2 as i32;
                }
            }
        }
        let total = (hk_total + sq_total) as f32 + n_tour + n_tour + 1.0;
        let done = (hk_done + sq_won) as f32 + won_tour + won_tour + if start { 1.0 } else { 0.0 };
        (done, total)
    }

    /// FUN_004C0F90: (done, total) of the Tokyo challenge: Tokyo's filler wins (at most `NumTokyoRaces`) and two per
    /// `TokyoTournament`.
    pub fn tokyo_progress(&self) -> (f32, f32) {
        let tasks = &self.tasks;
        let n = self.kb.p.tokyo_races;
        let wins = self.kb.filler_won(3).min(n);
        let ty = tasks.type_id("TokyoTournament");
        let count = ty.map_or(0, |ty| tasks.instances.iter().filter(|i| i.0 == ty).count()) as f32;
        let won = ty.map_or(0, |ty| tasks.retired_count(ty)) as f32;
        (wins as f32 + won + won, n as f32 + count + count)
    }

    /// FUN_004C0C80: the percentages (the unlocker's `PC` / `TP` conditions read the first two).
    pub fn percentages(&mut self) {
        let (d1, t1) = self.career_progress();
        let (d2, t2) = self.tokyo_progress();
        self.percent = [d1 * 100.0 / t1, d2 * 100.0 / t2, (d1 + d2) * 100.0 / (t1 + t2)];
        self.kb.p.career_percent = self.percent[0];
        self.kb.p.tokyo_percent = self.percent[1];
    }

    /// FUN_004C1090: `kCAR` (mode 2): the vehicles the `VP` condition passes (FUN_004D4548).
    fn cars_stat(&mut self) {
        let p = &self.kb.p;
        let n = (0..self.t.vehicles.len()).filter(|&i| p.all_vehicles || self.u.is_unlocked(p, career::Kind::Builtin(career::reward::VP), i as i32, true)).count();
        self.kb.stats.record("kCAR", Mode::Max, Value::Int(n as i32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn career() -> Option<Career> {
        let tune = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        Career::load(&tune, 777).ok()
    }

    /// A front end that plays every movie, buys a car in the garage and picks San Diego, until the root asks for a
    /// race.
    fn to_first_race(c: &mut Career) -> u16 {
        for _ in 0..16 {
            c.update();
            match c.root.state {
                4 => return c.root.uid,
                5 => {
                    c.leave();
                    c.movie_done();
                }
                7 if c.world.owned_cars == 0 => c.world.owned_cars = 1,
                7 => {
                    c.leave();
                    let (kb, root) = (&mut c.kb, &mut c.root);
                    root.cruise(kb, 0);
                }
                _ => {}
            }
        }
        0
    }

    #[test]
    fn the_first_race_won_books_the_career_and_stocks_san_diego() {
        let Some(mut c) = career() else { return };
        let uid = to_first_race(&mut c);
        assert_ne!(uid, 0, "CareerStart's race is asked for");
        assert_eq!(c.out.iter().filter(|e| matches!(e, Effect::Race(_))).count(), 1);
        assert_eq!(c.percent[0], 0.0);
        // The race is run and won: the session leaves the root in state 4 and sends event 0.
        c.leave();
        c.event(0, Some(0.5));
        assert_eq!(c.kb.won, 1);
        assert!(c.kb.find(uid).is_none(), "the record is in the history");
        let cs = c.tasks.type_id("CareerStart").unwrap();
        assert!(c.tasks.is_retired(cs, c.tasks.instance(cs, "CareerStart").unwrap()));
        assert_eq!((c.root.state, c.root.city), (3, 0));
        assert!(c.conditions.advance);
        assert!(0.0 < c.percent[0], "CareerStart counts toward the career percentage");
        // The flow stocked San Diego's hookmen now that CareerStart is retired.
        assert!(c.kb.offered().any(|o| o.r.city == 0 && o.r.hookman != -1), "{:?}", c.kb.offered().map(|o| (o.r.city, o.r.race, o.r.hookman)).collect::<Vec<_>>());
        c.update();
        assert!(c.out.contains(&Effect::Cruise(0)));
    }
}

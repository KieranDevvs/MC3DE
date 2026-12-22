//! The career root (X-13; progress.md "Career root"): DAT_00619E00 (FUN_004BF5A0, 100 bytes, vtable 0x633E00) with
//! its knowledge base +0x0C (`kb`, owning the unlocker and the task manager), the flow +0x10 (`flow`, with the
//! dynamic difficulty +0x1C, the side quests +0x20, the fillers +0x24 and the cruise conditions +0x28), the prize
//! money +0x14 (`career::Rewards`) and the race mediator +0x18. This is the career a front end drives: `reset`
//! (FUN_004BF768), `update` (FUN_004BFB88), `event` (FUN_004BFD60), `race_picked` (FUN_004C0010), `movie_done`
//! (FUN_004C0078) and `leave` (FUN_004C00D0); what the root asks of the race session and the menus comes out of
//! `out`.

use crate::career::{self, Conditions, Rewards, Tables, Unlocker};
use crate::dyndiff::{self, DynTune, RaceStat};
use crate::flow::Flow;
use crate::kb::{Found, Kb};
use crate::mediator::{Env, Mediator, RaceSetup};
use crate::stats::{Mode, Value};
use crate::taskmgr::{Ctx, Effect, Fields, Root, TaskMgr, World};

/// DAT_00619B10 +0x4C: the local players of a career session.
const PLAYERS: i32 = 1;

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
    /// The race mediator (flow +0x18) and the dynamic difficulty's tune (flow +0x1C, `dynamicdifficulty.progress`).
    pub mediator: Mediator,
    pub dd: DynTune,
    /// The race set-up block DAT_00619B14 as the last career race entry left it.
    pub session: Option<RaceSetup>,
    /// What the root asks of the race session and the menus (the effects past the career's own part).
    pub out: Vec<Effect>,
    /// The prize object's reward states (+0x6C / +0x70, FUN_004CECD0): the generic rewards with an unlocking rule
    /// (ascending id) and their state at the last race set-up.
    pub reward_states: Vec<(i32, bool)>,
    /// The prize object's race result: the prize paid +0xAC, the title +0xB0 (85 bytes) and the rank +0x15C (−1).
    pub race_prize: i32,
    pub race_title: String,
    pub race_rank: i32,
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
        let mediator = Mediator::new(tune("tune.racesetup").as_ref(), tune("vehilcesetup.progress").as_ref());
        let dd = tune("dynamicdifficulty.progress").as_ref().map_or_else(DynTune::default, DynTune::load);
        let mut c = Career {
            t,
            u,
            rewards,
            kb,
            flow,
            conditions,
            tasks,
            root: Root::default(),
            world: World::default(),
            percent: [0.0; 3],
            mediator,
            dd,
            session: None,
            out: Vec::new(),
            reward_states: Vec::new(),
            race_prize: 0,
            race_title: String::new(),
            race_rank: -1,
        };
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
        self.skill_stat();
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

    /// FUN_004BFB10: the knowledge base (FUN_004C7318, the task manager's FUN_004D2870 last), then the flow
    /// (FUN_004C3CF8) and the conditions. `play_hours` is the play time since the last save.
    pub fn save(&mut self, play_hours: f32) -> Fields {
        let mut f = Fields::default();
        self.kb.save(&mut f, &self.t, &self.tasks, play_hours);
        f.items.extend(self.tasks.save().items);
        self.flow.save(&mut f, &self.kb);
        self.conditions.save(&mut f);
        f
    }

    /// FUN_004BF990: the reset (FUN_004BF768), FUN_004BFAC0's loads (`old`: the import of an older save,
    /// DAT_006144F4, which also gives the task manager its fixups), then the percentages (FUN_004C0C80), `kCAR`
    /// (FUN_004C1090) and `kSKL` (FUN_004C1148).
    pub fn load_save(&mut self, f: &mut Fields, old: bool) {
        let seed = self.kb.seed;
        self.reset(seed);
        self.kb.load(f, &self.t, &self.tasks, old);
        {
            let (mut c, tasks) = self.ctx();
            tasks.load(f, &mut c, old);
        }
        self.flow.load_save(f, &mut self.kb);
        self.conditions.load(f);
        self.percentages();
        self.cars_stat();
        self.skill_stat();
    }

    /// FUN_004BFB88 and the effects of what it ran.
    pub fn update(&mut self) {
        let (mut c, tasks) = self.ctx();
        tasks.update(&mut c);
        self.effects();
    }

    /// The tasks' cruise update (FUN_004D3508 from the race update FUN_003DE5C8) and the effects a tournament's start
    /// asked for (its races' set-up, FUN_004A90C8).
    pub fn tournament_cruise(&mut self, tick: &crate::taskmgr::CruiseTick) -> Vec<crate::taskmgr::TourEvent> {
        let (mut c, tasks) = self.ctx();
        let out = tasks.cruise_update(&mut c, tick);
        self.effects();
        out
    }

    /// FUN_004A7400 with flow control (the tournament's activation at its race's build, FUN_004D3458): the root's
    /// holds +0x56 / +0x57 set (FUN_004C0820 / FUN_004C0828), the series' race started with `racing` racers past the
    /// players (autocross: the racer list's count less the players, vt+0x60; else FUN_003D9FE0, the AI vehicles),
    /// every counted flag cleared and the results menu at step 0. The race flags and the race state's +0x30 / +0x31
    /// are the caller's. None without a tournament in flow control.
    pub fn tournament_race(&mut self, racing: usize) -> Option<crate::taskmgr::TourRace> {
        let s = self.tasks.flow_tournament()?;
        s.t.race_start(racing);
        let names = s.t.def.opponents.iter().take(s.t.racing).cloned().collect();
        let rewards = s.t.races_done(false);
        self.root.menu_hold = true;
        self.root.hold = true;
        Some(crate::taskmgr::TourRace { names, rewards })
    }

    /// FUN_004A9420 (each frame of the tournament's race, FUN_004A7B60): the player once finished scores the points
    /// for its place, and so does each racing opponent once finished.
    pub fn tournament_score(&mut self, player: &crate::tasks::Racer, opponents: &[crate::tasks::Racer]) {
        let Some(s) = self.tasks.flow_tournament() else { return };
        let places: Vec<Option<i32>> = opponents.iter().map(|o| o.finished.then_some(o.place)).collect();
        s.t.score_finishers(player.finished.then_some(player.place), &places);
    }

    /// FUN_004A7B60's standings step (+0xF0 = 2): the rest scored (FUN_004A9570), the prize (FUN_004A9908: once past
    /// the last race and with a `Prize`, the money for the player's standing among the racers + 1, truncated, kept as
    /// the race's prize +0xAC with the standing +0x15C and the `NameShort` text as the title +0xB0, added to the money
    /// +0xAC0 and to `k$CE`), then once (+0xF5) past the last race the series' end (`SeriesEnd`; won: `kTOU` (mode 2)
    /// = the Tournament and TokyoTournament conditions (FUN_004AA8E8), the percentages (FUN_004C0C80), the flow's
    /// generation (FUN_004C3D48) and root +0x20). Returns None without a tournament in flow control, Some(None) when
    /// the end is not (or already) handled.
    pub fn tournament_standings(&mut self, player: &crate::tasks::Racer, opponents: &[crate::tasks::Racer], text: &dyn Fn(&str) -> String) -> Option<Option<crate::taskmgr::SeriesEnd>> {
        use crate::taskmgr::SeriesEnd;
        let tokyo = self.kb.city == 3;
        let s = self.tasks.flow_tournament()?;
        let places: Vec<i32> = opponents.iter().map(|o| o.place).collect();
        s.t.score_rest(player.place, &places);
        if let Some(m) = s.t.prize(&self.rewards) {
            self.race_prize = m;
            self.race_rank = s.t.standing();
            self.race_title = text(&s.t.def.name_short).chars().take(84).collect();
            self.kb.money += m;
            self.kb.stats.record("k$CE", Mode::Add, Value::Int(m));
        }
        if s.t.ended || !s.t.races_done(true) {
            return Some(None);
        }
        s.t.ended = true;
        let won = s.t.won();
        let label = if s.t.def.if_won.is_none() && s.t.def.sequence.len() <= s.t.index {
            if tokyo { "ContinueTokyoChallenge" } else { "ContinueCareer" }
        } else {
            "Continue"
        };
        // The race event synced before score_rest settled the remaining finishers.
        self.tasks.sync(&mut self.kb);
        if !won {
            self.percentages();
            return Some(Some(SeriesEnd::Lost));
        }
        let tasks = &self.tasks;
        let n: usize = ["Tournament", "TokyoTournament"].iter().filter_map(|ty| tasks.type_id(ty)).map(|ty| tasks.retired_count(ty)).sum();
        self.kb.stats.record("kTOU", Mode::Max, Value::Int(n as i32));
        self.percentages();
        self.flow.generate(&self.t, &self.u, &mut self.kb);
        self.root.changed = true;
        Some(Some(SeriesEnd::Won(label)))
    }

    /// FUN_003F0328 writes the four start words, leaving the city tag to the driving crumb.
    pub fn move_city(&mut self, city: usize) -> bool {
        let Some(start) = crate::triggers::CITY_CRUISE_STARTS.get(city) else { return false };
        if self.kb.city == city as i32 || !crate::career::city_rule(&self.u, &self.kb.p, city) {
            return false;
        }
        for (word, v) in self.kb.cruise_start.iter_mut().zip(start) {
            *word = v.to_bits() as i32;
        }
        self.root.cruise(&mut self.kb, city as i32);
        self.update();
        // PC autosave must see travel even immediately after a clean garage save.
        self.root.changed = true;
        true
    }

    /// Refresh the filler difficulty inputs before generating offers on entry or after shopping.
    pub fn select_garage_car(&mut self, garage: &crate::garage::Garage) {
        self.world.owned_cars = garage.slots.len().min(crate::garage::GARAGE_SLOTS) as u8;
        let slot = garage.slots.get(garage.current as usize);
        self.world.vehicle = slot.map_or(-1, |s| self.t.vehicle(&s.car));
        self.world.perf = slot.and_then(|s| s.performance.as_ref()).map_or(0, |p| p.rating.max(0));
    }

    /// FUN_004ABB10 reads DAT_006E08FC after the shop has committed any
    /// purchases. The count from the previous Continue can still be zero.
    pub fn leave_garage(&mut self, slots: usize, car: Option<&str>) {
        self.world.owned_cars = slots.min(crate::garage::GARAGE_SLOTS) as u8;
        let cop = car.and_then(|n| self.t.vehicle_recs.get(self.t.vehicle(n) as usize)).is_some_and(|r| r.cop());
        if car.is_none() || cop {
            self.event(5, None);
            self.root.set_city(self.kb.city);
        }
        self.update();
        self.leave();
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
                Effect::Race(uid) => self.race_setup(*uid),
                Effect::SetupRaces { uids, opponents, racers, tour } => {
                    self.setup_races(uids, *opponents, *racers, *tour);
                    continue;
                }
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

    /// The history record of the last run race (FUN_004C8328 → FUN_004C82C0 → FUN_004C8358), when no task is in flow
    /// control (FUN_004D3328: task manager +0x74 = −1), as the race-over menu's career items test it.
    fn last_run_outside_flow(&self) -> Option<crate::kb::Record> {
        if self.tasks.flow.is_some() {
            return None;
        }
        self.last_run_record()
    }

    /// FUN_0035B5F8's test: the last run race's hookman (+0x05, not −1) not yet beaten (FUN_004C8D78, kb +0xA94 +
    /// city·10 + hookman): its name's string id (the city record's +0x2C list), for `ContinueWithHookman`.
    pub fn continue_hookman(&self) -> Option<String> {
        let r = self.last_run_outside_flow()?;
        if r.hookman < 0 || self.kb.p.hookmen_beaten.get(r.city as usize)?.get(r.hookman as usize).copied().unwrap_or(false) {
            return None;
        }
        self.next_hookman_uid()?;
        Some(self.t.hookmen.get(r.city as usize).and_then(|l| l.get(r.hookman as usize)).cloned().unwrap_or_default())
    }

    /// FUN_0035B778's test: the last run race is a side quest's (+0x06 ≥ 0) and an open race, then a put-aside one,
    /// has the same class in the same city: the class, for `ContinueWithSideQuest` with `SQ_<class>`.
    pub fn continue_side_quest(&self) -> Option<usize> {
        let r = self.last_run_outside_flow()?;
        self.next_side_quest_uid()?;
        Some(r.side_quest as usize)
    }

    fn next_side_quest_uid(&self) -> Option<u16> {
        let r = self.last_run_outside_flow()?;
        let same = |o: &crate::kb::Record| o.side_quest >= 0 && o.side_quest == r.side_quest && o.city == r.city;
        self.kb.open.iter().map(|o| &o.r).chain(self.kb.put_aside.iter().map(|p| &p.o.r)).find(|o| same(o)).map(|o| o.uid)
    }

    fn next_hookman_uid(&self) -> Option<u16> {
        let r = self.last_run_outside_flow()?;
        let h = self.kb.find_hookman(r.city as i32, r.hookman as i16)?;
        self.kb.hookman_open_race(h).map(|i| self.kb.open[i].r.uid)
            .or_else(|| self.kb.hookman_put_aside_race(h).map(|i| self.kb.put_aside[i].o.r.uid))
    }

    // Both result-menu searches include deferred offers. Race setup reads only open ones.
    fn continue_series(&mut self, uid: Option<u16>) {
        if let Some(uid) = uid {
            if let Some(i) = self.kb.find_put_aside(uid) {
                self.kb.reopen(i);
            }
            self.root.state = 4;
            self.root.set_uid(&self.kb, uid);
        } else {
            let city = self.kb.city as i32;
            self.root.cruise(&mut self.kb, city);
        }
        self.update();
        self.leave();
    }

    /// ContinueWithHookman (FUN_003596B8, FUN_004C09F8).
    pub fn continue_with_hookman(&mut self) {
        self.continue_series(self.next_hookman_uid());
    }

    /// ContinueWithSideQuest (FUN_00359748, FUN_004C0AE0).
    pub fn continue_with_side_quest(&mut self) {
        self.continue_series(self.next_side_quest_uid());
    }

    /// The history record of the last run race (FUN_004C8328 → FUN_004C82C0 → FUN_004C8358).
    fn last_run_record(&self) -> Option<crate::kb::Record> {
        let uid = self.kb.last_run();
        if uid == 0 {
            return None;
        }
        let i = self.kb.find_history(uid)?;
        Some(self.kb.history.get(i).r)
    }

    /// FUN_001A9780's career part: a game state (the cruise world, a movie, a race) torn down resets the root
    /// (FUN_004C0898: its state cleared, the holds released); the session then reports what ended
    /// (`movie_done`, `event`).
    pub fn teardown(&mut self) {
        self.root.reset();
    }

    /// FUN_004CECD0 (the race set-up FUN_003DEAB8, outside the replay): the generic rewards' states now (FUN_004D7860
    /// on +0x6C, `IsUnlocked(0, id, 1)`) copied to +0x70; the found list (+0xA8) and its paid flags emptied.
    pub fn snapshot_rewards(&mut self) {
        self.race_prize = 0;
        self.race_rank = -1;
        let keys = self.u.keys_of(career::Kind::Builtin(0));
        self.reward_states = keys.into_iter().map(|id| (id, self.u.is_unlocked(&self.kb.p, career::Kind::Builtin(0), id, true))).collect();
    }

    /// FUN_003DD8A8's career part (race state 6's enter, once per race, outside the replay): FUN_004CED58 pays the
    /// current race's prize for `rank` of `last` (the vehicles less the players, plus 1) when its `PrizeMoney` is not
    /// negative (FUN_004CE920, truncated; non-zero marks the career changed, root +0x20) and keeps the rank; then
    /// FUN_004CEE10 writes the title. Returns the prize, which the caller adds to the money +0xAC0 and to `k$CE`.
    pub fn pay_race(&mut self, rank: i32, last: i32, text: &dyn Fn(&str) -> String) -> i32 {
        let Some(i) = self.kb.current_index() else {
            self.race_rank = rank;
            return self.race_prize;
        };
        let entry = self.kb.open[i];
        if 0.0 <= entry.prize {
            self.race_prize = self.rewards.for_rank(entry.prize, rank, last) as i32;
            if self.race_prize != 0 {
                self.root.changed = true;
            }
        }
        self.race_rank = rank;
        self.race_title(entry.r, rank, text);
        self.race_prize
    }

    /// FUN_004CEE10: the rewards screen's title (+0xB0, at most 84 characters). Outside a side quest (+0x06 bit 7):
    /// the race's `CM_<name>` without a hookman; with one (city +0x34 record, name +0x2C, the open hookman's races
    /// beaten +0x0C) `RewardsBeatHookTitle` (name) when won and the hookman's `NumRaces` ≤ beaten + 1, else
    /// `RewardsHookRaceTitle` (name, beaten + 1, races). In a side quest of class k `RewardsSideQuestTitle`
    /// (`SQ_<class>`, beaten + 1 (FUN_004D1160: the class's three counts), total (FUN_004D1120: `RacesTotal` over
    /// the first three cities)).
    fn race_title(&mut self, r: crate::kb::Record, rank: i32, text: &dyn Fn(&str) -> String) {
        use crate::strings::{printf, Arg};
        let city = r.city as usize;
        let title = if r.side_quest < 0 {
            if r.hookman < 0 {
                let race = self.t.races.get(city).and_then(|l| l.get(r.race as usize)).cloned().unwrap_or_default();
                text(&format!("CM_{race}"))
            } else {
                let h = r.hookman as usize;
                let count = self.t.hook_recs.get(city).and_then(|l| l.get(h)).map_or(0, |x| x.num_races as i32);
                let name = text(self.t.hookmen.get(city).and_then(|l| l.get(h)).map_or("", String::as_str));
                let beaten = self.kb.find_hookman(city as i32, r.hookman as i16).map_or(0, |k| self.kb.p.hookman_progress[k].2 as i32);
                if rank == 1 && count <= beaten + 1 {
                    printf(&text("RewardsBeatHookTitle"), &[Arg::S(&name)])
                } else {
                    printf(&text("RewardsHookRaceTitle"), &[Arg::S(&name), Arg::D(beaten + 1), Arg::D(count)])
                }
            }
        } else {
            let k = r.side_quest as usize;
            let total: i32 = self.flow.side_quests.total.iter().map(|c| c.get(k).copied().unwrap_or(0) as i32).sum();
            let beaten: i32 = self.kb.p.side_quest_wins.get(k).map_or(0, |w| w.iter().map(|&b| b as i32).sum());
            let class = crate::hud::VEHICLE_CLASSES.get(k).copied().unwrap_or("");
            printf(&text("RewardsSideQuestTitle"), &[Arg::S(&text(&format!("SQ_{class}"))), Arg::D(beaten + 1), Arg::D(total)])
        };
        self.race_title = title.chars().take(84).collect();
    }

    /// FUN_004CF118 → FUN_004CF148(+0x74, 10): the `IndividualRewards` items (indices) whose unlocking id's generic
    /// reward differs from the snapshot and is now unlocked, in key order: each changed key's name (FUN_004D56A8)
    /// looked up in the items sorted by unlocking id (+0x30, lower_bound then FUN_00432EC8's equality). An eleventh
    /// hangs the game (FUN_004CF148 loops); the port stops at ten.
    pub fn new_rewards(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for &(id, was) in &self.reward_states {
            let now = self.u.is_unlocked(&self.kb.p, career::Kind::Builtin(0), id, true);
            if now == was || !now {
                continue;
            }
            let Some(name) = self.t.generic.get(id as usize) else { continue };
            if let Some(i) = self.rewards.items.iter().position(|it| &it.unlock == name) {
                out.push(i);
                if out.len() == 10 {
                    break;
                }
            }
        }
        out
    }

    /// FUN_004C0010: the player picked a race (state 4 with its uid, the career changed, the tasks told).
    pub fn race_picked(&mut self, uid: u16) {
        self.root.state = 4;
        self.root.set_uid(&self.kb, uid);
        self.root.changed = true;
        // FUN_004D3730 → vt+0x34: no class acts on it (every vtable has the base's FUN_005DE3D0).
        self.cars_stat();
        self.skill_stat();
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
        self.skill_stat();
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

    /// FUN_004C1148: `kSKL` (mode 3): the career difficulty (flow 2) placed between the difficulties of orders 0
    /// and 200, × 100 / 1.8, truncated (FUN_00550BE0; 0 below 0).
    fn skill_stat(&mut self) {
        let d = self.career_difficulty(2);
        let (a, b) = (self.order_difficulty(0), self.order_difficulty(200));
        let v = (d - a) * (100.0 / ((b - a) * 1.8));
        let v = if 0.0 <= v { v as u32 as i32 } else { 0 };
        self.kb.stats.record("kSKL", Mode::Set, Value::Int(v));
    }

    /// FUN_004C2258: the difficulty of a career order (between the first and the last order of the table).
    pub fn order_difficulty(&self, co: i32) -> f32 {
        let first = self.kb.orders.first().map_or(0, |o| o.0 as i32);
        let last = self.kb.orders.get(self.kb.last_order.max(0) as usize).map_or(200, |o| o.0 as i32);
        self.dd.for_order(co, first, last)
    }

    /// The race records the skill estimate reads: the won history entries (FUN_004C1CB0) and the open races
    /// (FUN_004C1DE8); the pace is the record's default difficulty over its city race's modifier.
    fn race_stats(&self) -> (Vec<RaceStat>, Vec<RaceStat>) {
        let modifier = |city: i8, race: i16| {
            (0 <= race).then(|| self.t.recs.get(city as usize).and_then(|l| l.get(race as usize))).flatten().map_or(1.0, |r| r.difficulty_modifier)
        };
        let hist = self
            .kb
            .history
            .iter()
            .filter(|h| h.won)
            .map(|h| RaceStat {
                eval: h.r.difficulty,
                retries: h.r.retry_score,
                target: h.r.target_retry_score,
                paced: h.r.side_quest < 0 && h.r.hookman == -1,
                pace: h.r.default_difficulty / modifier(h.r.city, h.r.race),
                aside: false,
            })
            .collect();
        let open = self
            .kb
            .open
            .iter()
            .map(|o| RaceStat {
                eval: o.difficulty(),
                retries: o.r.retry_score,
                target: o.r.target_retry_score,
                paced: o.is_filler(),
                pace: o.r.default_difficulty / modifier(o.r.city, o.r.race),
                aside: o.task_type != 0,
            })
            .collect();
        (hist, open)
    }

    /// FUN_004C1BF8: the skill estimate (−1 without a won race).
    pub fn skill_estimate(&self) -> f32 {
        let (hist, open) = self.race_stats();
        dyndiff::skill_estimate(&self.dd, &hist, &open, self.order_difficulty(self.kb.p.career_order as i32))
    }

    /// FUN_004C2198's blend: min(the history fade (FUN_004C2078, the won races), the flow's applicability
    /// (FUN_004C20F0: the previous races outside Tokyo for flow 0, in Tokyo for 1)).
    fn blend(&self, flow: i32) -> f32 {
        let played = self.kb.history.iter().filter(|h| h.won).count() as i32;
        let count = if flow == 0 { self.kb.previous.count } else { self.kb.previous_tokyo.count } as i32;
        self.dd.history_fade(played).min(self.dd.applicability(flow, count))
    }

    /// FUN_004C2368(flow): the career difficulty at the profile's order.
    pub fn career_difficulty(&self, flow: i32) -> f32 {
        let base = self.order_difficulty(self.kb.p.career_order as i32);
        let est = self.skill_estimate();
        if est == -1.0 {
            return self.dd.at_career_start * base;
        }
        let a = self.blend(flow);
        est * a + self.dd.at_career_start * base * (1.0 - a)
    }

    /// FUN_004C1A38: a race's difficulty set up: its career order (a side quest's from the side quests' progress,
    /// FUN_004D11B0; a main-flow race without one takes the profile's), its default difficulty (the order's × the
    /// city race's modifier), its target retries (FUN_004C22E0) and its difficulty (vt+0x0C) from the skill
    /// estimate blended in; a filler's scaled by its relative difficulty.
    pub fn difficulty_setup(&mut self, f: Found) {
        let mut o = *self.kb.rec(f);
        let co = if 0 <= o.r.side_quest {
            let v = self.flow.side_quests.career_order(&self.kb, o.r.side_quest as usize);
            o.career_order = v;
            v
        } else if o.is_filler() || o.career_order != 0xFF {
            o.career_order
        } else {
            o.career_order = self.kb.p.career_order;
            o.career_order
        } as i32;
        let modifier = (0 <= o.r.race)
            .then(|| self.t.recs.get(o.r.city as usize).and_then(|l| l.get(o.r.race as usize)))
            .flatten()
            .map_or(1.0, |r| r.difficulty_modifier);
        let at = self.order_difficulty(co);
        let base = at * modifier;
        let first = self.kb.orders.first().map_or(0, |o| o.0 as i32);
        let last = self.kb.orders.get(self.kb.last_order.max(0) as usize).map_or(200, |o| o.0 as i32);
        o.r.target_retry_score = (self.dd.target_retries_end - self.dd.target_retries_start) * ((co - first) as f32 / (last - first) as f32)
            + self.dd.target_retries_start;
        let est = self.skill_estimate();
        let mut d = if est == -1.0 {
            self.dd.at_career_start * base
        } else {
            // FUN_004C21E8: the estimate carried to the race's order.
            let r = est * (at / self.order_difficulty(self.kb.p.career_order as i32)) * modifier;
            let a = self.blend((o.r.city == 3) as i32);
            r * a + self.dd.at_career_start * base * (1.0 - a)
        };
        if o.is_filler() {
            d *= o.relative_difficulty;
        }
        o.r.default_difficulty = base;
        o.r.adjusted = false;
        o.set_difficulty(d);
        *self.kb.rec_mut(f) = o;
    }

    /// FUN_004CCC58 on a record with the career's environment (FUN_004D7F50's skill ratio for the record's city).
    fn setup_basis(&mut self, f: Found) {
        let mut o = *self.kb.rec(f);
        let skill = self.order_difficulty(self.kb.p.career_order as i32) / self.career_difficulty((o.r.city == 3) as i32);
        let mut e = Env { t: &self.t, u: &self.u, kb: &mut self.kb, sel_seed: &mut self.flow.sel_seed, players: PLAYERS, skill };
        self.mediator.setup_basis(&mut e, &mut o);
        *self.kb.rec_mut(f) = o;
    }

    /// FUN_004C03B0's career part for the race `uid` (the root's state part is `Root::race`): the difficulty set up
    /// when the record has none (FUN_004C1A38), the mediator's setup (FUN_004C05E8), the conditions advanced
    /// (FUN_004C14F8) and the race set-up block filled (FUN_004BE370, the conditions' time and weather,
    /// FUN_004CD2B0).
    fn race_setup(&mut self, uid: u16) {
        let Some(i) = self.kb.find_open(uid) else {
            self.conditions.apply(&self.u, &self.kb.p, &mut self.kb.seed);
            return;
        };
        let f = Found::Open(i);
        if self.kb.open[i].r.difficulty < 0.0 {
            self.difficulty_setup(f);
        }
        // FUN_004C05E8: once per record; the mediator plays the record's career order (left to the profile's for a
        // task race) and a side quest skips the selector's skill ratio.
        let o = self.kb.open[i];
        if !o.opponent_configs_set {
            self.mediator.reset();
            if 0 <= o.r.side_quest || o.is_filler() || 0 <= o.r.hookman {
                self.mediator.order = o.career_order as i32;
            }
            if 0 <= o.r.side_quest {
                self.mediator.setup.side_quest = true;
            }
            self.setup_basis(f);
        }
        self.conditions.apply(&self.u, &self.kb.p, &mut self.kb.seed);
        let o = self.kb.open[i];
        let race_type = self.t.recs.get(o.r.city as usize).and_then(|l| l.get(o.r.race as usize)).map_or(-1, |r| r.race_type);
        let mut s = self.mediator.slots(&self.t, &self.kb, &o, self.conditions.weather);
        s.city = o.r.city as i32;
        s.race = o.r.race as i32;
        s.time = self.conditions.time;
        s.weather = self.conditions.weather;
        s.race_type = race_type;
        s.f0c = if race_type == 21 { 0 } else { 4 };
        self.session = Some(s);
    }

    /// FUN_004AB118's (CareerStart, `tour` None) and FUN_004A90C8's (a tournament, its vehicle class) mediator part:
    /// always a race starter, never cops, the opponent count forced; the first race set up (CareerStart: only when
    /// its defined racers leave opponents to pick, else their upgrade levels; a tournament plays its class as the
    /// side quest and takes autocross opponents within the budget), its opponents copied to the other races, then
    /// every race set up with those opponents kept (FUN_004ACF18).
    fn setup_races(&mut self, uids: &[u16], opponents: i32, racers: i32, tour: Option<i32>) {
        let Some(first) = uids.first().and_then(|&u| self.kb.find(u)) else { return };
        let m = &mut self.mediator;
        m.reset();
        m.starter = 2;
        m.arcade = true;
        m.cops = 1;
        m.setup.forced = opponents;
        match tour {
            None => {
                if racers < opponents {
                    m.setup.preset = racers;
                    m.setup.fixed = racers;
                    self.setup_basis(first);
                } else {
                    let co = self.kb.p.career_order;
                    Mediator::upgrades(&self.t, self.kb.rec_mut(first), co);
                }
                self.kb.rec_mut(first).opponent_configs_set = true;
            }
            Some(class) => {
                m.setup.autocross_budget = true;
                let any = class == crate::tasks::ANY_CLASS;
                if !any {
                    self.kb.rec_mut(first).r.side_quest = class as i8;
                }
                self.setup_basis(first);
                if !any {
                    self.kb.rec_mut(first).r.side_quest = -1;
                }
            }
        }
        crate::taskmgr::copy_opponents(&mut self.kb, &self.t, uids, first);
        let s = &mut self.mediator.setup;
        s.preset = opponents;
        s.fixed = opponents;
        s.config_from = opponents;
        for &uid in uids {
            if let Some(f) = self.kb.find(uid) {
                self.setup_basis(f);
            }
        }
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

    fn reload(c: &mut Career) -> Career {
        let mut restored = career().unwrap();
        restored.load_save(&mut c.save(0.0), false);
        restored.world.owned_cars = 1;
        restored
    }

    fn advance(c: &mut Career) {
        c.update();
        c.leave();
        finish_movies(c);
    }

    fn finish_movies(c: &mut Career) {
        for _ in 0..20 {
            if c.root.left_state != 5 {
                return;
            }
            c.teardown();
            c.movie_done();
            c.update();
            c.leave();
        }
        panic!("movie loop");
    }

    fn beat_rival(c: &mut Career, city: usize, key: &str) {
        let index = c.t.hookmen[city]
            .iter()
            .position(|n| n.eq_ignore_ascii_case(key))
            .unwrap_or_else(|| panic!("{key} {:?}", c.t.hookmen[city]));
        let count = c.t.hook_recs[city][index].num_races;
        for n in 0..count {
            if c.root.left_state == 3 {
                let mut cruise = crate::cruise::Cruise::new(Default::default());
                cruise.schedule(&mut c.kb, city as i8, 0.0, true);
                while cruise.activate(&mut c.kb, city as i8, 9999.0).is_some() {}
                let uid =
                    c.kb.open
                        .iter()
                        .find(|o| o.r.city as usize == city && o.r.hookman as usize == index)
                        .unwrap_or_else(|| {
                            panic!(
                                "no {key} race {n} {:?}",
                                c.kb.open.iter().map(|o| (o.r.city, o.r.hookman)).collect::<Vec<_>>()
                            )
                        })
                        .r
                        .uid;
                c.race_picked(uid);
                advance(c);
            }
            assert_eq!(c.root.left_state, 4, "{key} race {n}");
            let i = c.kb.current_index().unwrap_or_else(|| {
                panic!(
                    "no active race {key} {n}, uid {} aside {:?}",
                    c.kb.current,
                    c.kb.find_put_aside(c.kb.current)
                )
            });
            assert_eq!(c.kb.open[i].r.hookman as usize, index);

            c.event(0, None);
            if n + 1 < count {
                assert!(c.continue_hookman().is_some(), "{key} after race {n}");
                if n == 0 && key == "Culture_1_part_1" {
                    let uid = c.next_hookman_uid().unwrap();
                    let i = c.kb.find_open(uid).unwrap();
                    c.kb.put_aside_open(i);
                    assert!(c.continue_hookman().is_some());
                }
                c.continue_with_hookman();
                finish_movies(c);
            } else {
                advance(c);
            }
        }
        assert!(c.kb.p.hookmen_beaten[city][index]);
    }

    #[test]
    fn rival_tournament_city_chain() {
        let Some(mut c) = career() else { return };
        let slot = crate::garage::Slot {
            car: "vp_d_scion_tc_05".into(),
            performance: Some(crate::garage::Performance { parts: [0; 15], changed_bits: 0, rating: 4 }),
            ..Default::default()
        };
        c.select_garage_car(&crate::garage::Garage { slots: vec![slot], current: 0 });
        assert!(c.world.vehicle >= 0);
        assert_eq!(c.world.perf, 4);
        continue_in(&mut c, 0);
        continue_in(&mut c, 0);
        c.event(0, None);
        advance(&mut c);
        beat_rival(&mut c, 0, "Culture_1_part_1");
        beat_rival(&mut c, 0, "Luxury_1_part_1");
        beat_rival(&mut c, 0, "Chopper_1_part_1");
        c.tasks.activate_cruise(&c.t, &c.kb, Some((0, 3)));
        let marker = c
            .tasks
            .cruise_labels(false)
            .into_iter()
            .find(|t| t.name_long.contains("SDAutoX"))
            .unwrap()
            .marker;
        let mut tick = crate::taskmgr::CruiseTick {
            busy: false,
            flashing: false,
            car: marker,
            radius: 8.0,
            session_city: 0,
            dt: 0.1,
        };
        tick.car[0] += 20.0;
        c.tournament_cruise(&tick);
        tick.car = marker;
        tick.flashing = true;
        assert!(c.tournament_cruise(&tick).contains(&crate::taskmgr::TourEvent::Start));
        c.event(0, None);
        advance(&mut c);
        let racer = |place| crate::tasks::Racer {
            finished: true,
            place,
            time: 50.0 + place as f32,
            name: String::new(),
        };
        let balance = c.kb.money;
        let mut count = 0;
        while c.root.left_state == 4 {
            count += 1;
            assert!(count <= 3);
            let race = c.tournament_race(6).unwrap();
            let opponents: Vec<_> = (0..race.names.len()).map(|i| racer(i as i32 + 2)).collect();
            c.tournament_score(&racer(1), &opponents);
            c.event(0, None);
            let end = c.tournament_standings(&racer(1), &opponents, &|n| n.into()).unwrap();

            assert_eq!(end, (count == 3).then_some(crate::taskmgr::SeriesEnd::Won("Continue")));
            if count == 3 {
                assert_eq!(c.tournament_standings(&racer(1), &opponents, &|n| n.into()), Some(None));
            }
            assert_eq!(c.kb.money, balance + if count == 3 { 5000 } else { 0 });
            let mut restored = career().unwrap();
            restored.load_save(&mut c.save(0.0), false);
            assert_eq!(restored.kb.money, c.kb.money);

            assert_eq!(
                restored.t.task_retired(&restored.kb.p, "Tournament", "SDAutoX"),
                count == 3
            );
            advance(&mut c);
        }
        assert_eq!(count, 3);

        assert!(!crate::career::city_rule(&c.u, &c.kb.p, 1));
        beat_rival(&mut c, 0, "Culture_1_part_2");
        assert!(crate::career::city_rule(&c.u, &c.kb.p, 1));
        assert!(!crate::career::city_rule(&c.u, &c.kb.p, 2));
        c = reload(&mut c);
        assert!(crate::career::city_rule(&c.u, &c.kb.p, 1));
        // The Movers line fires after a save point with no other pending changes.
        let mut travel = reload(&mut c);
        travel.root.changed = false;
        let tag = travel.kb.cruise_start[4];
        assert!(!travel.move_city(2));
        assert!(!travel.move_city(3));
        assert!(!travel.root.changed);
        assert!(travel.move_city(1));
        // The travel's finish reports event 0 from the cruise (FUN_003EE308): what the move queued stays (here
        // the arrival's movie, state 5), and with no race entered nothing is paid.
        let queued = travel.root.state;
        let money = travel.pay_race(1, 1, &|id: &str| id.to_string());
        travel.event(0, None);
        assert_eq!((money, travel.root.state, travel.root.last_event, travel.kb.city), (0, queued, 0, 1));
        assert!(travel.root.changed);
        assert_eq!(travel.kb.cruise_start[4], tag);
        assert_eq!(reload(&mut travel).kb.city, 1);
        continue_in(&mut c, 1);
        beat_rival(&mut c, 1, "SUV_1_part_1");
        beat_rival(&mut c, 1, "Culture_2_part_1");
        beat_rival(&mut c, 1, "Muscle_2_part_1");
        beat_rival(&mut c, 1, "SUV_2_part_1");
        assert!(!crate::career::city_rule(&c.u, &c.kb.p, 2));
        beat_rival(&mut c, 1, "Muscle_2_part_2");
        assert!(crate::career::city_rule(&c.u, &c.kb.p, 2));
        c = reload(&mut c);
        assert!(crate::career::city_rule(&c.u, &c.kb.p, 2));
        continue_in(&mut c, 2);
        assert_eq!(c.kb.city, 2);
    }

    /// The tournament at one of the city's markers, for some car it takes, won race by race. False when none is offered.
    fn win_tournament(c: &mut Career) -> bool {
        let label = (0..crate::tasks::ANY_GROUP).flat_map(|g| (0..crate::tasks::ANY_CLASS).map(move |k| (g, k))).find_map(|car| {
            c.tasks.activate_cruise(&c.t, &c.kb, Some(car));
            c.tasks.cruise_labels(false).into_iter().next()
        });
        let Some(label) = label else { return false };
        let city = c.kb.city;
        let mut tick = crate::taskmgr::CruiseTick { busy: false, flashing: false, car: label.marker, radius: 8.0, session_city: city, dt: 0.1 };
        tick.car[0] += 20.0;
        c.tournament_cruise(&tick);
        tick.car = label.marker;
        tick.flashing = true;
        assert!(c.tournament_cruise(&tick).contains(&crate::taskmgr::TourEvent::Start), "{} does not start", label.name_long);
        c.event(0, None);
        advance(c);
        let racer = |place| crate::tasks::Racer { finished: true, place, time: 50.0 + place as f32, name: String::new() };
        for _ in 0..20 {
            if c.root.left_state != 4 {
                return true;
            }
            let race = c.tournament_race(6).unwrap();
            let opponents: Vec<_> = (0..race.names.len()).map(|i| racer(i as i32 + 2)).collect();
            c.tournament_score(&racer(1), &opponents);
            c.event(0, None);
            c.tournament_standings(&racer(1), &opponents, &|n| n.into());
            advance(c);
        }
        panic!("{} never ends", label.name_long);
    }

    /// The whole career, every race won: the cities open in turn, and the career and the Tokyo challenge both reach
    /// 100 % through the offers, tournaments and movies the game itself makes, saved and loaded on the way.
    #[test]
    fn a_career_played_to_the_end_reaches_100_percent() {
        let Some(mut c) = career() else { return };
        c.world.owned_cars = 1;
        c.world.vehicle = c.t.vehicle("vp_d_scion_tc_05");
        let mut won = [0; 4];
        let mut series = 0;
        let mut seen = std::collections::BTreeSet::new();
        for round in 0..2000 {
            if 100.0 <= c.percent[2] {
                break;
            }
            let mut moved = false;
            for city in [0, 1, 2, 3] {
                if city != 0 && !crate::career::city_rule(&c.u, &c.kb.p, city) {
                    continue;
                }
                if seen.insert(city) {
                    println!("round {round}: city {city} open at {:?}", c.percent);
                }
                for _ in 0..6 {
                    match continue_in(&mut c, city as i32).0.last() {
                        Some(7) => c.leave_garage(1, Some("vp_d_scion_tc_05")),
                        Some(4) => {
                            c.event(0, None);
                            advance(&mut c);
                        }
                        _ => {}
                    }
                    if c.root.left_state == 3 {
                        break;
                    }
                }
                assert_eq!(c.root.left_state, 3, "round {round}: city {city} does not reach the cruise");
                if win_tournament(&mut c) {
                    (series, moved) = (series + 1, true);
                    continue;
                }
                let mut cruise = crate::cruise::Cruise::new(Default::default());
                cruise.schedule(&mut c.kb, city as i8, 0.0, true);
                while cruise.activate(&mut c.kb, city as i8, 9999.0).is_some() {}
                let pick = c.kb.open.iter().filter(|o| o.r.city as usize == city).max_by_key(|o| (o.r.hookman != -1, o.r.side_quest != -1)).map(|o| (o.r.uid, o.r.hookman == -1 && o.r.side_quest == -1));
                let Some((uid, filler)) = pick else { continue };
                // A filler counts in Tokyo alone.
                if filler && city != 3 {
                    continue;
                }
                c.race_picked(uid);
                advance(&mut c);
                assert_eq!(c.root.left_state, 4, "round {round}: race {uid:x} in city {city}");
                c.event(0, None);
                advance(&mut c);
                (won[city], moved) = (won[city] + 1, true);
            }
            if round % 25 == 24 {
                let (percent, world) = (c.percent, c.world);
                c = reload(&mut c);
                c.world = world;
                c.percentages();
                assert_eq!(c.percent, percent, "round {round}: the reload changes the percentages");
            }
            if !moved {
                let open: Vec<_> = c.kb.open.iter().map(|o| (o.r.city, o.r.hookman, o.r.side_quest)).collect();
                let left: Vec<_> = (0..3).flat_map(|k| c.t.hookmen[k].iter().enumerate().filter(move |(h, _)| !c.kb.p.hookmen_beaten[k][*h]).map(move |(_, n)| (k, n.clone())).collect::<Vec<_>>()).collect();
                panic!("round {round}: nothing left to race at {:?} (career {:?}, Tokyo {:?}), won {won:?}, {series} series, open {open:?}, unbeaten {left:?}", c.percent, c.career_progress(), c.tokyo_progress());
            }
        }
        println!("won {won:?} races and {series} series: {:?}", c.percent);
        assert_eq!(c.percent, [100.0; 3]);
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

    /// MenuCareer's Continue (FUN_003496C8 → FUN_004C0898, FUN_004C0270, FUN_004BFB88, FUN_004C00D0) as the game's
    /// `career_continue` drives it, each movie played to its end (`teardown`, `movie_done`, the update, `leave`);
    /// gives the states left and the movies asked for.
    fn continue_in(c: &mut Career, city: i32) -> (Vec<i32>, Vec<String>) {
        c.root.reset();
        let (kb, root) = (&mut c.kb, &mut c.root);
        root.cruise(kb, city);
        c.update();
        c.leave();
        let (mut states, mut movies) = (Vec::new(), Vec::new());
        for _ in 0..8 {
            states.push(c.root.left_state);
            movies.extend(std::mem::take(&mut c.out).into_iter().filter_map(|e| if let Effect::Movie(m) = e { Some(m) } else { None }));
            if c.root.left_state != 5 {
                break;
            }
            c.teardown();
            c.movie_done();
            c.update();
            c.leave();
        }
        (states, movies)
    }

    #[test]
    fn first_purchase_leaves_garage_for_ordered_race_tutorial() {
        let Some(mut c) = career() else { return };
        assert_eq!(continue_in(&mut c, 0).0.last(), Some(&7));
        assert_eq!(c.world.owned_cars, 0);
        c.leave_garage(1, Some("vp_d_scion_tc_05"));
        assert_eq!(c.root.left_state, 5);
        assert!(c.out.iter().any(|e| matches!(e, Effect::Movie(name) if name == "Tutorial/Tordchek")));
        c.teardown();
        c.movie_done();
        c.update();
        c.leave();
        assert_eq!(c.root.left_state, 4);
        assert_eq!(c.session.as_ref().unwrap().race, 1);
    }

    /// A new career with a car: the first Continue plays the story intro and the customisation tutorial, then asks
    /// for the garage; the next plays the order-check tutorial and starts CareerStart's race (San Diego's race 1,
    /// three hookman cars, at midnight).
    #[test]
    fn continue_plays_the_start_movies_then_the_first_race() {
        let Some(mut c) = career() else { return };
        c.world.owned_cars = 1;
        let (states, movies) = continue_in(&mut c, 0);
        assert_eq!(states, [5, 5, 7]);
        assert_eq!(movies, ["Story/Sgameint", "Tutorial/Tcustom"]);
        let (states, movies) = continue_in(&mut c, 0);
        assert_eq!(states, [5, 4]);
        assert_eq!(movies, ["Tutorial/Tordchek"]);
        let s = c.session.as_ref().unwrap();
        assert_eq!((s.city, s.race, s.time, s.weather), (0, 1, 1, 0));
        let configs: Vec<_> = s.slots.iter().flatten().map(|x| x.config.as_str()).collect();
        assert_eq!(configs, ["hookman_sd_Culture_1_part_1", "hookman_sd_Luxury_1_part_1", "hookman_sd_Muscle_1_part_1"]);
    }

    /// The race-end save point's write (`App::career_save`): after CareerStart's race is won the career's stream goes
    /// through the profile's JSON save, and a career loaded from it (FUN_004BF990) carries the win, the retired
    /// CareerStart and the stocked races.
    #[test]
    fn a_won_career_survives_the_save() {
        let Some(mut c) = career() else { return };
        c.world.owned_cars = 1;
        continue_in(&mut c, 0);
        continue_in(&mut c, 0);
        let uid = c.kb.current;
        assert_ne!(uid, 0);
        c.event(0, None);
        let mut save = crate::save::Save::new("t");
        save.set_career(&c.save(0.5));
        let text = serde_json::to_string(&save).unwrap();
        let back = crate::save::Save::parse(&text).unwrap();
        let mut d = career().unwrap();
        d.load_save(&mut back.career().unwrap(), false);
        assert_eq!(d.kb.won, c.kb.won);
        assert!(d.kb.find(uid).is_none());
        let cs = d.tasks.type_id("CareerStart").unwrap();
        assert!(d.tasks.is_retired(cs, d.tasks.instance(cs, "CareerStart").unwrap()));
        assert_eq!(d.kb.offered().count(), c.kb.offered().count());
        assert_eq!(d.percent, c.percent);
        assert!(matches!(d.kb.stats.get("ghTP"), Some(crate::stats::Value::Float(h)) if h == 0.5));
    }

    /// The career's stream through the PS2's binary block (X-21, `careerstream`): every field has a writer, the
    /// block fits its 25,000 bytes and reading it back gives the same career and the same fields.
    #[test]
    fn a_career_survives_the_binary_stream() {
        let Some(mut c) = career() else { return };
        c.world.owned_cars = 1;
        continue_in(&mut c, 0);
        continue_in(&mut c, 0);
        c.event(0, None);
        let fields = c.save(0.5);
        let bytes = crate::careerstream::encode(&fields).unwrap();
        assert!(bytes.len() <= crate::careerstream::BLOCK);
        let mut f = crate::taskmgr::Fields::from_stream(&bytes).unwrap();
        let mut d = career().unwrap();
        d.load_save(&mut f, false);
        assert!(f.stream_done(), "every byte read");
        assert_eq!(d.kb.won, c.kb.won);
        assert_eq!(d.kb.money, c.kb.money);
        assert_eq!(d.percent, c.percent);
        let again = d.save(0.0);
        let strip = |f: &crate::taskmgr::Fields| f.items.iter().filter(|(k, _)| k != "v" && k != "eId" && k != "sId").cloned().collect::<Vec<_>>();
        assert_eq!(strip(&again), strip(&fields), "the reloaded career writes the same fields (stats aside: ghTP adds)");
    }

    /// FUN_004CD108 for an arcade race: the mediator picks at most the asked count, all of a chosen car when one is.
    #[test]
    fn arcade_setup_fills_the_slots() {
        let Some(mut c) = career() else { return };
        // A San Diego race with seven `OpponentCount`.
        let Some(race) = c.t.recs[0].iter().position(|r| r.opponents == 7 && r.race_type != 21) else { return };
        let mut e = Env { t: &c.t, u: &c.u, kb: &mut c.kb, sel_seed: &mut c.flow.sel_seed, players: 1, skill: 1.0 };
        let (o, s) = c.mediator.arcade_setup(&mut e, 0, race as i32, 3, -1, 40, false, 0);
        assert_eq!(o.career_order, 55);
        assert!(s.slots.len() <= 3 && !s.slots.is_empty(), "{s:?}");
        for k in s.slots.len()..7 {
            assert_eq!(s.mask >> k & 1, 0, "{s:?}");
        }
        let car = s.slots[0].as_ref().unwrap().car;
        let mut e = Env { t: &c.t, u: &c.u, kb: &mut c.kb, sel_seed: &mut c.flow.sel_seed, players: 1, skill: 1.0 };
        let (_, s) = c.mediator.arcade_setup(&mut e, 0, race as i32, 2, car, 40, false, 0);
        assert_eq!(s.slots.iter().flatten().map(|s| s.car).collect::<Vec<_>>(), [car, car], "{s:?}");
    }

    /// The set-up block's opponents are real cars with their presets and upgrade levels.
    fn check_session(c: &Career) {
        let s = c.session.as_ref().expect("a race entry fills the set-up block");
        assert!(!s.slots.is_empty() && s.slots.len() <= 8, "{s:?}");
        for slot in s.slots.iter().flatten() {
            assert!((0..c.t.vehicles.len() as i32).contains(&slot.car), "{s:?}");
            assert!(!slot.config.is_empty() && (0..=100).contains(&slot.upgrade), "{s:?}");
        }
    }

    #[test]
    fn career_races_get_opponents_from_the_mediator() {
        let Some(mut c) = career() else { return };
        let uid = to_first_race(&mut c);
        let o = *c.kb.rec(c.kb.find(uid).unwrap());
        assert!(o.opponent_configs_set && 0 < o.num_opponents);
        check_session(&c);
        c.leave();
        c.event(0, Some(0.5));
        c.update();
        // A San Diego hookman race picked from the offered ones.
        let hook = c.kb.offered().find(|o| o.r.city == 0 && o.r.hookman != -1).map(|o| o.r.uid).expect("a hookman race");
        // Movies the tasks play first (the navigation tutorial) are watched, then the race is picked again.
        for _ in 0..8 {
            c.race_picked(hook);
            c.update();
            if c.root.state != 5 {
                break;
            }
            c.teardown();
            c.movie_done();
            c.update();
            if c.root.state == 4 {
                break;
            }
        }
        assert_eq!((c.root.state, c.root.uid), (4, hook));
        let o = *c.kb.rec(c.kb.find(hook).unwrap());
        assert!(o.opponent_configs_set && 0 < o.num_opponents && 0.0 <= o.r.difficulty);
        let h = &c.t.hook_recs[0][o.r.hookman as usize];
        assert_eq!(o.opponents.iter().take(o.num_opponents as usize).filter(|p| p[0] as i32 == h.vehicle as i8 as i32).count() >= 1, true, "the hookman's car races");
        check_session(&c);
        assert!(c.kb.stats.get("kSKL").is_some());
        // Won and the hookman not yet beaten: the race-over menu offers `ContinueWithHookman`, which asks for the
        // hookman's next race.
        let h = o.r.hookman as usize;
        c.leave();
        c.event(0, Some(0.5));
        if c.kb.p.hookmen_beaten[0][h] {
            assert_eq!(c.continue_hookman(), None);
            return;
        }
        assert_eq!(c.continue_hookman().as_deref(), Some(c.t.hookmen[0][h].as_str()));
        assert_eq!(c.continue_side_quest(), None);
        let k = c.kb.find_hookman(0, h as i16).expect("the hookman is taken on");
        let next = c.kb.hookman_open_race(k).map(|i| c.kb.open[i].r.uid).or_else(|| c.kb.hookman_put_aside_race(k).map(|i| c.kb.put_aside[i].o.r.uid)).expect("its next race");
        c.out.clear();
        c.continue_with_hookman();
        // A task's movie may come first (state 5); the race follows it.
        for _ in 0..8 {
            if c.root.left_state != 5 {
                break;
            }
            c.teardown();
            c.movie_done();
            c.update();
            c.leave();
        }
        assert_eq!(c.root.left_state, 4, "{:?}", c.out);
        assert!(c.out.contains(&Effect::Race(next)), "{:?}", c.out);
    }

    #[test]
    fn a_saved_career_loads_back_the_same() {
        let Some(mut c) = career() else { return };
        let uid = to_first_race(&mut c);
        c.leave();
        c.event(0, Some(0.5));
        c.update();
        // A movie in control is watched first (a loaded movie gives control up, FUN_004ABDE8).
        for _ in 0..8 {
            if c.root.state != 5 {
                break;
            }
            c.teardown();
            c.movie_done();
            c.update();
        }
        c.kb.collect(1, 3);
        c.kb.car_configs[2] = "Hummer_7".into();
        let saved = c.save(1.5);
        assert_eq!(c.kb.stats.get("ghTP"), Some(Value::Float(1.5)));
        let Some(mut d) = career() else { return };
        let mut f = saved.clone();
        d.load_save(&mut f, false);
        assert_eq!(f.items.len(), saved.items.len());
        assert_eq!((d.kb.won, d.kb.money, d.kb.seed, d.kb.uid_counter), (c.kb.won, c.kb.money, c.kb.seed, c.kb.uid_counter));
        assert_eq!(d.kb.open, c.kb.open);
        assert_eq!(d.kb.put_aside, c.kb.put_aside);
        assert_eq!(d.kb.history, c.kb.history);
        assert!(d.kb.history.iter().any(|h| h.r.uid == uid && h.won));
        assert_eq!(d.kb.p.hookman_progress, c.kb.p.hookman_progress);
        assert_eq!(d.kb.p.logos, c.kb.p.logos);
        assert_eq!(d.tasks.retired, c.tasks.retired);
        assert_eq!(d.conditions, c.conditions);
        assert_eq!(d.percent, c.percent);
        // Saving the loaded career writes the same stream (no play time since).
        let again = d.save(0.0);
        for (i, (a, b)) in again.items.iter().zip(&saved.items).enumerate() {
            assert_eq!(a, b, "field {i}");
        }
        assert_eq!(again, saved);
    }

}

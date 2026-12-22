//! The career cruise's hookman driver (record type 1 → FUN_003FDB60, path vtable 0x630E28; race.md "Career cruise:
//! the hookman cars") and the cruise class's handling of its cars (vt+0x40 FUN_003E6F90).
//!
//! Ported: the reset FUN_003FE530; the update FUN_003FDDD8 (the sight sweep and contact time, the flash test, the
//! follow and race-to-start states 1..5, the pick state 6, the follow countdown and the lost flag); the behaviours the
//! states select: 4 the patrol along the hookman-cruise route (FUN_0040DCA8, as the cop's state 3), 5 the drive to a
//! point (FUN_0040BD20 with the point target +0x1F0, no lead, the done test on), 1 the follow route (the race route,
//! `ai_route`) and 0 the stop; and FUN_003E6F90's outcomes (`Hookmen::handle`).

use glam::{Mat3, Vec3};
use mc3_assets::race::{Route, Shortcut};
use mc3_assets::roadgraph::RoadGraph;

use crate::ai_route::{AiRoute, RouteWalk};
use crate::cop::{self, ChasePlanner, CopCar, CopDrive, Goal, Neighbour, Watch};

/// DAT_00618B14 / DAT_00618B18: the flash range in x-z and in y (m).
pub const FLASH_RANGE: f32 = 50.0;
pub const FLASH_HEIGHT: f32 = 5.0;
/// FUN_003FDDD8: a player seen by the sweep holds off a pick for this long (s).
pub const CONTACT_TIME: f32 = 5.0;
/// FUN_0040FBC8: the watch's sweep and sight radii (40 m).
pub const WATCH_RADIUS: f32 = 40.0;
/// FUN_003FDCE8 (the hookman path's vt+0xC, run once by the racer set-up FUN_00402700 at 0x402BC8): the watch's
/// radii 40 m and its angle rate 3 rad/s (the cops keep FUN_0040FBC8's 2).
pub const WATCH_RATE: f32 = 3.0;
/// FUN_003FDB60: +0x1DC (the follow range², 40000) and +0x1E0 (the countdown, 5 s) before the cruise's set-up.
pub const FOLLOW_RANGE2: f32 = 40000.0;
pub const FOLLOW_COUNTDOWN: f32 = 5.0;
/// FUN_003E8A64 with a follow race of one opponent: +0x1E0 = 7.5 s (+0x1DC = `FollowMaxDistance`²).
pub const SET_UP_COUNTDOWN: f32 = 7.5;
/// FUN_003E8A64: the race-to-start point's radius (FUN_003FE728).
pub const START_RADIUS: f32 = 5.0;
/// FUN_003E6F90: a follow is made when its route is done with the player within 28 m (784 = 28²).
pub const MADE_RANGE2: f32 = 784.0;

/// A local player as the flash test sees it (FUN_003FDDD8's loop over DAT_0061B1E0).
#[derive(Clone, Copy, Debug)]
pub struct Player {
    pub pos: Vec3,
    /// Car +0x15C bit 1: the wreck mode (FUN_002DD890(car, 2) from the damage response FUN_002D49D8, its only setter).
    pub held: bool,
    /// Racer +0x5D (won) or +0x98 (finished).
    pub done: bool,
    /// Car +0x13E: HEADLIGHTS held.
    pub headlights: bool,
}

/// Behaviour 5 aimed at a point (+0x1F0, its position +0x224 and range +0x230; FUN_0040B950(0) / FUN_0040B958(0): no
/// lead and the done test on).
#[derive(Clone, Debug, Default)]
pub struct PointChase {
    point: Vec3,
    radius: f32,
    /// +0x158 / +4: done (set on arrival; a new plan clears both, FUN_0040ED98).
    pub done: bool,
    pub planner: ChasePlanner,
    remembered: Option<(Vec3, Vec3)>,
}

impl PointChase {
    /// The behaviour's enter FUN_0040B840 (the planner reset).
    fn enter(point: Vec3, radius: f32) -> PointChase {
        PointChase { point, radius, ..Default::default() }
    }

    /// A new target object (its position and range) under the running behaviour: no enter, so the planner and the
    /// done flags stay.
    pub fn retarget(&mut self, point: Vec3, radius: f32) {
        (self.point, self.radius) = (point, radius);
    }

    pub fn route_mut(&mut self) -> &mut Option<crate::ai_route::AiRoute> {
        &mut self.planner.route
    }

    /// The path frame with behaviour 5: FUN_0040BA58's waypoints once the x-z distance reaches both the range and
    /// 1 + 79·k m (as the cop's chase; nothing below either), else
    /// FUN_0040BD20: within the range in x-z done (FUN_0040E9F0 clears the planner's roads), the stop; within 80 m the
    /// point, the unit direction to it, factor 1; beyond, the remembered goal, window or road fallback.
    pub fn drive(&mut self, g: Option<&RoadGraph>, me: &CopCar) -> CopDrive {
        let to = self.point - me.pos;
        let d = (to.x * to.x + to.z * to.z).sqrt();
        let k = ((me.speed * 2.2369 - 10.0) / 90.0).clamp(0.0, 1.0);
        if let Some(g) = g
            && self.radius <= d
            && 1.0 + 79.0 * k <= d
        {
            if self.planner.replan(g, me.pos, me.rot.z_axis, self.point) {
                self.remembered = None;
                self.done = false;
            }
            // FUN_0040BA58 gives the window's waypoints only with both roads found (+0x188 / +0x18A) and while the
            // behaviour is not done (+4, which a window update leaving it empty sets); else FUN_0040BD20 below.
            if self.planner.start.is_some() && self.planner.end.is_some() && self.planner.route.as_ref().is_some_and(|r| !r.done) {
                return CopDrive::Route;
            }
        }
        if d <= self.radius {
            self.planner.start = None;
            self.planner.end = None;
            self.done = true;
            return CopDrive::Stop;
        }
        if d <= 80.0 {
            return CopDrive::Goal(Goal { point: self.point, dir: to.normalize_or_zero(), speed: 1.0, floor: 0.0 });
        }
        match g {
            Some(g) => {
                let window = self.planner.route.as_ref().map(|r| &r.window.waypoints).filter(|w| 2 <= w.len()).map(|w| (Vec3::new(w[0].x, 0.0, w[0].z), Vec3::new(w[1].x, 0.0, w[1].z)));
                CopDrive::Goal(cop::chase_fallback(g, me.pos, me.rot.z_axis, self.point, &mut self.remembered, window))
            }
            None => CopDrive::Goal(Goal { point: self.point, dir: to.normalize_or_zero(), speed: 1.0, floor: 0.0 }),
        }
    }
}

/// The hookman driver's state.
#[derive(Clone, Debug)]
pub struct HookmanAi {
    /// Set when the update ran FUN_002DF9A0 on the player's car (the flash in state 0, the follower lost): the
    /// caller re-applies the car's ability locks (`career::player_locks`) and clears it.
    pub relock: bool,
    /// +0x1CC: 0 cruising (no target), 1..3 following, 4 / 5 racing to the start, 6 picked.
    pub state: u8,
    /// The current behaviour (+0x174): 0 stop, 1 the follow route, 4 the route walk, 5 the drive to a point.
    pub behaviour: u8,
    /// +0x1E4 (FUN_003E8A64): 0 follow, 1 race to the start, 2 a plain pick; +0x224 the start point.
    pub mode: u8,
    pub point: Option<Vec3>,
    /// +0x1D4: the hookman-cruise route (record +0x50; its laps the race's).
    cruise: Option<(Route, i32)>,
    /// The current route's walk (+0x10: the cruise route, else the follow route).
    pub walk: Option<RouteWalk>,
    /// Behaviour 4's lane (+0x10, a road-graph segment).
    pub lane: Option<u16>,
    /// The behaviour's enter waits for the first step (it needs the road graph, the car and a draw).
    pending: bool,
    /// +0x1D8: the follow route (record +0x54) with its laps and shortcuts; behaviour 1's route on it.
    follow: Option<(Route, i32, Vec<Shortcut>)>,
    route: Option<AiRoute>,
    /// Behaviour 5.
    chase: Option<PointChase>,
    /// +0x1C8: the target (a local player index; the port has one).
    pub target: Option<usize>,
    /// +0x274: a player's car has touched this one since the reset (FUN_003E73C8 → path vt+0x38).
    pub bumped: bool,
    /// +0x1C4 the countdown, +0x1E0 its reset, +0x1DC the follow range², +0x1D0 lost.
    pub countdown: f32,
    pub countdown_reset: f32,
    pub range2: f32,
    pub lost: bool,
    /// +0x270: the contact time; +0x250 the sight sweep.
    contact: f32,
    watch: Watch,
    /// +0x1C: the follow distance (1..3), or the target's distance to the point less its own (4, 5).
    pub distance: f32,
    /// The car's triple at +0x1348: its race's uid and `HookmanIdx` (record +0x18 the hookman for the texts).
    pub uid: u16,
    pub hookman: i8,
}

impl HookmanAi {
    /// FUN_003FDB60, the set-up FUN_003E8A64 (`follow_range` from a follow race of one opponent: +0x1DC / +0x1E0; the
    /// mode and point) and the race start's reset (vt+0x10 FUN_003FDD28 → FUN_003FE530).
    pub fn new(cruise: Option<(Route, i32)>, follow: Option<(Route, i32, Vec<Shortcut>)>, mode: u8, point: Option<Vec3>, follow_range: Option<f32>) -> HookmanAi {
        let (range2, countdown_reset) = match follow_range {
            Some(r) => (r * r, SET_UP_COUNTDOWN),
            None => (FOLLOW_RANGE2, FOLLOW_COUNTDOWN),
        };
        let mut h = HookmanAi {
            relock: false,
            state: 0,
            behaviour: 0,
            mode,
            point,
            cruise,
            walk: None,
            lane: None,
            pending: false,
            follow,
            route: None,
            chase: None,
            target: None,
            bumped: false,
            countdown: 0.0,
            countdown_reset,
            range2,
            lost: false,
            contact: 0.0,
            watch: Watch::default(),
            distance: 0.0,
            uid: 0,
            hookman: -1,
        };
        h.reset();
        h
    }

    /// FUN_003FE530 / FUN_003FE4D0 without the global latch (the caller sets it, `Hookmen::latch`): no target, not lost,
    /// countdown 0, the contact time 0, the watch reset (FUN_0040FC30), the current route the cruise route (else the
    /// follow route) with its walk reset (FUN_00407D80), state 0 with behaviour 4 when that route has waypoints
    /// (route +6) else 0, both behaviours reset. (The headlights off, FUN_002F7608(car, 0), and FUN_003FA048 are the
    /// caller's.)
    pub fn reset(&mut self) {
        self.target = None;
        self.bumped = false;
        self.lost = false;
        self.countdown = 0.0;
        self.contact = 0.0;
        self.watch = Watch { sweep: WATCH_RADIUS, sight: WATCH_RADIUS, rate: WATCH_RATE, ..Default::default() };
        let current = self.cruise.clone().or_else(|| self.follow.as_ref().map(|(r, laps, _)| (r.clone(), *laps)));
        self.walk = current.map(|(r, laps)| RouteWalk::new(r, laps));
        let patrol = self.walk.as_ref().is_some_and(|w| w.route.start() != 0);
        self.state = 0;
        self.behaviour = if patrol { 4 } else { 0 };
        self.pending = patrol;
        self.lane = None;
        self.route = None;
        self.chase = None;
    }

    /// FUN_003FE6A8 / FUN_003FE718.
    pub fn following(&self) -> bool {
        (1..=3).contains(&self.state)
    }
    pub fn racing(&self) -> bool {
        (4..=5).contains(&self.state)
    }
    /// vt+0x34 FUN_003FE680: the follow (3) or the race to the start (5) is done.
    pub fn done(&self) -> bool {
        matches!(self.state, 3 | 5)
    }
    /// FUN_003FE6C8: following with the countdown running.
    pub fn counting(&self) -> bool {
        self.following() && self.countdown < self.countdown_reset
    }

    /// The route the path frame drives for `CopDrive::Route`: behaviour 1's follow route or behaviour 5's planned one.
    pub fn route_mut(&mut self) -> &mut Option<AiRoute> {
        match (self.behaviour, &mut self.chase) {
            (5, Some(c)) => &mut c.planner.route,
            _ => &mut self.route,
        }
    }

    /// Behaviour 1 on the follow route (FUN_0040CB18, its walk reset FUN_00407D80 and the behaviour's reset).
    fn follow_route(&mut self, g: Option<&RoadGraph>) {
        self.behaviour = 1;
        self.chase = None;
        self.route = match (&self.follow, g) {
            (Some((r, laps, sc)), Some(g)) => AiRoute::new(r.clone(), *laps, sc.clone(), g),
            _ => None,
        };
    }

    /// Behaviour 1's done (+4, set by FUN_004198F0 when a drive step leaves its window empty); or it has no route.
    fn route_done(&self) -> bool {
        self.route.as_ref().is_none_or(|r| r.done)
    }

    /// The update FUN_003FDDD8 (every frame, before the path frame). `rot` is the car's rotation, `players` the local
    /// players, `cops` the cop cars' positions (the cop list 0x7141E8), `busy` FUN_003E97A0 (`Hookmen::busy`), `latch` DAT_00618B1C. Returns true when a flash took a target.
    pub fn update(&mut self, g: Option<&RoadGraph>, pos: Vec3, rot: Mat3, players: &[Player], cops: &[Vec3], busy: bool, latch: &mut bool, dt: f32) -> bool {
        // FUN_0040FC50: the sweep about the car (its position the centre); a cop car (the cop list DAT_007141E8, count
        // DAT_00618B50) inside its sight (FUN_0040FE70) sets the contact time.
        self.watch.sweep_about(rot, pos, dt);
        self.contact = (self.contact - dt).max(0.0);
        if cops.iter().any(|&c| self.watch.sees(c)) {
            self.contact = CONTACT_TIME;
        }
        if self.target.is_none() || self.state == 0 {
            for (i, p) in players.iter().enumerate() {
                if p.held || busy || p.done {
                    continue;
                }
                let (dx, dz) = (pos.x - p.pos.x, pos.z - p.pos.z);
                let near = dx * dx + dz * dz < FLASH_RANGE * FLASH_RANGE && (pos.y - p.pos.y).abs() < FLASH_HEIGHT;
                if !(near && (p.headlights || self.bumped) && *latch) {
                    continue;
                }
                // FUN_002DF9A0 re-applies the player's car's ability locks (the caller, `relock`); the latch is cleared.
                self.relock = true;
                *latch = false;
                if self.contact != 0.0 {
                    return false;
                }
                self.target = Some(i);
                match self.mode {
                    1 => {
                        self.chase = Some(PointChase::enter(self.point.unwrap_or(Vec3::ZERO), START_RADIUS));
                        self.behaviour = 5;
                        self.state = 4;
                    }
                    0 => {
                        self.countdown = self.countdown_reset;
                        // With a cruise route: a drive to the follow route's first node (FUN_00408AA0: its road's
                        // centre, y 0, and its +0x18 as the range).
                        let first = self.follow.as_ref().and_then(|(r, laps, _)| {
                            let w = RouteWalk::new(r.clone(), *laps);
                            let node = w.route.nodes.get(w.current()?)?;
                            g?.roads.get(node.road as usize).map(|road| (Vec3::new(road.unknown_08[0], 0.0, road.unknown_08[1]), road.unknown_18))
                        });
                        match (self.cruise.is_some(), first) {
                            (true, Some((point, radius))) => {
                                self.chase = Some(PointChase::enter(point, radius));
                                self.behaviour = 5;
                                self.state = 1;
                            }
                            _ => {
                                self.follow_route(g);
                                self.state = 2;
                            }
                        }
                    }
                    _ => self.state = 6,
                }
                return true;
            }
            return false;
        }
        let b5_done = self.behaviour == 5 && self.chase.as_ref().is_some_and(|c| c.done);
        if self.state == 1 && b5_done {
            self.follow_route(g);
            self.state = 2;
        }
        if self.state == 2 && self.behaviour == 1 && self.route_done() {
            self.state = 3;
        }
        if self.state == 4 && b5_done {
            self.behaviour = 0;
            self.state = 5;
        }
        let Some(t) = self.target.and_then(|i| players.get(i)) else { return false };
        if self.following() {
            let d = ((pos.x - t.pos.x).powi(2) + (pos.z - t.pos.z).powi(2)).sqrt();
            if self.range2 < d * d {
                self.countdown -= dt;
                if self.countdown < 0.0 {
                    self.lost = true;
                    // The latch set again, with FUN_002DF9A0 on the target's car (`relock`).
                    self.relock = true;
                    *latch = true;
                }
            } else {
                self.countdown = self.countdown_reset;
            }
            self.distance = d;
        } else if self.racing() {
            let point = self.point.unwrap_or(Vec3::ZERO);
            let theirs = ((t.pos.x - point.x).powi(2) + (t.pos.z - point.z).powi(2)).sqrt();
            let mine = ((pos.x - point.x).powi(2) + (pos.z - point.z).powi(2)).sqrt();
            self.distance = theirs - mine;
        }
        false
    }

    /// The route-walk point (FUN_0040DEA8): the current node's intersection centre (road +0x08), y 0.
    fn walk_point(&self, g: &RoadGraph) -> Option<Vec3> {
        let w = self.walk.as_ref()?;
        let node = w.route.nodes.get(w.current()?)?;
        let c = g.roads.get(node.road as usize)?.unknown_08;
        Some(Vec3::new(c[0], 0.0, c[1]))
    }

    /// The path frame (vt+0x14 FUN_003FDD78 → FUN_003FA988) by the behaviour: 4 its enter (FUN_0040DCE0: the walk
    /// steps on with a draw, then the lane toward its point) on the first step, then its goal (FUN_0040D140 while
    /// FUN_0040DF10 runs), as the cop's patrol (`cop::cruise4_advance`, `cop::cruise_goal`); 5 the point drive;
    /// 1 the follow route (`CopDrive::Route` on `route_mut`); else the stop.
    pub fn step(&mut self, g: Option<&RoadGraph>, me: &CopCar, neighbours: &[Neighbour], rand01: &mut dyn FnMut() -> f32) -> CopDrive {
        match self.behaviour {
            5 => return self.chase.as_mut().map_or(CopDrive::Stop, |c| c.drive(g, me)),
            1 => return if self.route.is_some() { CopDrive::Route } else { CopDrive::Stop },
            4 => {}
            _ => return CopDrive::Stop,
        }
        let Some(g) = g else { return CopDrive::Stop };
        if std::mem::take(&mut self.pending) {
            if let Some(w) = &mut self.walk {
                w.advance(rand01());
            }
            let point = self.walk_point(g).unwrap_or(Vec3::ZERO);
            self.lane = cop::cruise_lane_toward(g, me.pos, point);
        }
        let heading = crate::avoid::racer_heading(me.rot.z_axis, me.steer, me.vel);
        let point = self.walk_point(g);
        if !cop::cruise4_advance(g, &mut self.lane, me.pos, heading, point) {
            return CopDrive::Stop;
        }
        let c = cop::cruise_goal(g, self.lane.unwrap(), me.pos, me.rot.z_axis, me.width, me.length, neighbours);
        CopDrive::Goal(Goal { point: c.point, dir: c.dir, speed: 0.0, floor: c.speed })
    }
}

/// A hookman car as FUN_003E6F90 reads it.
#[derive(Clone, Copy, Debug, Default)]
pub struct CarView {
    pub state: u8,
    pub lost: bool,
    pub counting: bool,
    pub countdown: f32,
    /// The player's car within 28 m (x-z) of the hookman's.
    pub near: bool,
}

impl CarView {
    pub fn of(h: &HookmanAi, near: bool) -> CarView {
        CarView { state: h.state, lost: h.lost, counting: h.counting(), countdown: h.countdown, near }
    }
}

/// What FUN_003E6F90 does this frame (each car by its index among the hookman cars).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// FUN_003E7C08: the follow made, the race of the car picked (`Prepare_To_Race`, event 0x1B).
    FollowMade(usize),
    /// FUN_003E7B08: lost (`hud_you_lost`, event 0x1A), the car's driver reset.
    Lost(usize),
    /// FUN_003E7770: a follow starts (`hud_follow`, events 0x17 / 0x34).
    Follow(usize),
    /// Text 4 `hud_keep_up` (event 0x19).
    KeepUp,
    /// Text 2 `hud_catch_up` with the warning (event 0x18), or text 3 the warning number (`%d`).
    CatchUp(i32),
    Warning(i32),
    /// FUN_003E7860: a race to the start (`hud_race_to_race_start`, events 0x1E / 0x34).
    RaceToStart(usize),
    /// The hookman reached the start first: event 0x1D and its car in mode 4 (FUN_002DD890), once.
    HookmanThere(usize),
    /// FUN_003E7950: a plain pick (`Prepare_To_Race`).
    Pick(usize),
}

/// The cruise class's hookman fields: +0x12C8 the followed car, +0x12CC the raced one, +0x12D0 the warning shown,
/// +0x1484 the hookman's arrival handled, DAT_00618B1C the flash latch.
#[derive(Clone, Debug)]
pub struct Hookmen {
    pub followed: Option<usize>,
    pub raced: Option<usize>,
    pub warning: i32,
    pub arrived: bool,
    pub latch: bool,
}

impl Default for Hookmen {
    fn default() -> Self {
        Hookmen { followed: None, raced: None, warning: 0, arrived: false, latch: true }
    }
}

impl Hookmen {
    /// FUN_003E97A0: a car followed or raced, or any car in states 1..6 (FUN_003FE760).
    pub fn busy(&self, cars: &[CarView]) -> bool {
        self.followed.is_some() || self.raced.is_some() || cars.iter().any(|c| (1..=6).contains(&c.state))
    }

    /// FUN_003E6F90 (every unpaused frame after the offers and the racers). `picked` is the race's +0x0D and
    /// `race_state` the cruise's race state.
    pub fn handle(&mut self, cars: &[CarView], picked: bool, race_state: u8) -> Option<Outcome> {
        let (mut f, mut r, mut made, mut pick, mut lost, mut warn) = (None, None, None, None, None, None);
        for (k, c) in cars.iter().enumerate() {
            if (1..=3).contains(&c.state) {
                f = Some(k);
                if c.lost {
                    lost = Some(k);
                } else if c.state == 3 {
                    if c.near {
                        made = Some(k);
                    }
                } else if c.counting {
                    warn = Some((c.countdown / 1.5) as i32 + 1);
                }
            } else if (4..=5).contains(&c.state) {
                r = Some(k);
                if c.state == 5 {
                    made = Some(k);
                }
            } else if c.state == 6 {
                made = Some(k);
                pick = Some(k);
            }
        }
        let mut out = None;
        'end: {
            if let (Some(f), Some(_)) = (f, made) {
                if !picked {
                    out = Some(Outcome::FollowMade(f));
                }
                self.followed = Some(f);
                break 'end;
            }
            if picked || 6 <= race_state {
                self.followed = f;
                break 'end;
            }
            if let Some(l) = lost {
                out = Some(Outcome::Lost(l));
                self.followed = None;
                break 'end;
            }
            if let (Some(f), None) = (f, self.followed) {
                out = Some(Outcome::Follow(f));
                self.followed = Some(f);
                break 'end;
            }
            match warn {
                None if self.warning != 0 => {
                    out = Some(Outcome::KeepUp);
                    self.followed = f;
                    break 'end;
                }
                Some(w) if self.warning != w => {
                    out = Some(if self.warning != 0 { Outcome::Warning(w) } else { Outcome::CatchUp(w) });
                    self.warning = w;
                    self.followed = f;
                    break 'end;
                }
                _ => {}
            }
            match r {
                None => out = pick.map(Outcome::Pick),
                Some(r) if self.raced.is_none() => {
                    out = Some(Outcome::RaceToStart(r));
                    self.arrived = false;
                    self.followed = f;
                    break 'end;
                }
                Some(r) if made.is_some() => {
                    if self.arrived {
                        self.followed = f;
                        break 'end;
                    }
                    out = Some(Outcome::HookmanThere(r));
                    self.arrived = true;
                }
                _ => {}
            }
            self.followed = f;
        }
        self.raced = r;
        if warn.is_none() {
            self.warning = 0;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(n: usize) -> Route {
        let mut r = Route::default();
        for _ in 0..n {
            r.nodes.push(Default::default());
        }
        r
    }

    #[test]
    fn the_reset_patrols_a_route_with_waypoints() {
        let h = HookmanAi::new(None, None, 2, None, None);
        assert_eq!((h.state, h.behaviour, h.range2, h.countdown_reset), (0, 0, 40000.0, 5.0));
        assert_eq!(HookmanAi::new(Some((route(2), 1)), None, 0, None, None).behaviour, 0);
        let h = HookmanAi::new(Some((route(3), 1)), None, 0, None, Some(200.0));
        assert_eq!((h.state, h.behaviour, h.pending, h.range2, h.countdown_reset), (0, 4, true, 40000.0, 7.5));
    }

    fn player(pos: Vec3, headlights: bool) -> Player {
        Player { pos, held: false, done: false, headlights }
    }

    #[test]
    fn a_flash_picks_and_a_cop_in_the_sweep_holds_it_off() {
        let rot = Mat3::IDENTITY;
        let dt = 1.0 / 60.0;
        // Behind (+z; the sweep looks along −z): out of the 40 m sight, inside 50 m.
        let behind = player(Vec3::new(0.0, 1.0, 45.0), true);
        let mut latch = true;
        let mut h = HookmanAi::new(None, None, 2, None, None);
        assert!(!h.update(None, Vec3::ZERO, rot, &[player(behind.pos, false)], &[], false, &mut latch, dt));
        assert!(h.update(None, Vec3::ZERO, rot, &[behind], &[], false, &mut latch, dt));
        assert_eq!((h.state, h.target, latch), (6, Some(0), false));
        assert!(h.relock, "the flash runs FUN_002DF9A0 on the player's car");
        // A bump (path +0x274) does as a flash, until the reset.
        let mut latch = true;
        let mut h = HookmanAi::new(None, None, 2, None, None);
        h.bumped = true;
        assert!(h.update(None, Vec3::ZERO, rot, &[player(behind.pos, false)], &[], false, &mut latch, dt));
        h.reset();
        assert!(!h.bumped);
        // A cop car ahead in the sweep's sight: the flash only clears the latch.
        let ahead = player(Vec3::new(0.0, 0.0, -30.0), true);
        let mut latch = true;
        let point = Vec3::new(500.0, 0.0, 0.0);
        let mut h = HookmanAi::new(None, None, 1, Some(point), None);
        assert!(!h.update(None, Vec3::ZERO, rot, &[ahead], &[Vec3::new(0.0, 0.0, -30.0)], false, &mut latch, dt));
        assert_eq!((h.state, latch), (0, false));
        // A busy cruise, or too high: nothing.
        let mut latch = true;
        assert!(!h.update(None, Vec3::ZERO, rot, &[behind], &[], true, &mut latch, dt));
        assert!(!h.update(None, Vec3::ZERO, rot, &[player(Vec3::new(0.0, 6.0, 45.0), true)], &[], false, &mut latch, dt));
        assert!(latch);
        // Race to the start: behaviour 5 at the point, state 4; done within 5 m → behaviour 0, state 5.
        h.contact = 0.0;
        assert!(h.update(None, Vec3::ZERO, rot, &[behind], &[], false, &mut latch, dt));
        assert_eq!((h.state, h.behaviour), (4, 5));
        let me = CopCar { pos: Vec3::new(497.0, 0.0, 0.0), rot, vel: Vec3::ZERO, speed: 0.0, steer: 0.0, width: 1.0, length: 2.0 };
        let far = CopCar { pos: Vec3::new(100.0, 0.0, 0.0), ..me };
        assert!(matches!(h.step(None, &far, &[], &mut || 0.5), CopDrive::Goal(_)));
        assert_eq!(h.step(None, &me, &[], &mut || 0.5), CopDrive::Stop);
        h.update(None, me.pos, rot, &[behind], &[], false, &mut latch, dt);
        assert_eq!((h.state, h.behaviour, h.done()), (5, 0, true));
        assert!((h.distance - ((500.0f32 * 500.0 + 45.0 * 45.0).sqrt() - 3.0)).abs() < 1e-3);
    }

    #[test]
    fn a_follow_counts_down_out_of_range_and_is_lost() {
        let rot = Mat3::IDENTITY;
        let mut latch = true;
        // No cruise route: the follow route at once (behaviour 1, state 2).
        let mut h = HookmanAi::new(None, Some((route(3), 1, Vec::new())), 0, None, Some(100.0));
        assert!(h.update(None, Vec3::ZERO, rot, &[player(Vec3::new(0.0, 0.0, 45.0), true)], &[], false, &mut latch, 1.0 / 60.0));
        assert_eq!((h.state, h.behaviour, h.countdown), (2, 1, 7.5));
        // Without a graph there is no route: done at once → state 3.
        let far = player(Vec3::new(0.0, 0.0, 150.0), false);
        h.update(None, Vec3::ZERO, rot, &[far], &[], false, &mut latch, 1.0);
        assert_eq!((h.state, h.countdown, h.counting()), (3, 6.5, true));
        for _ in 0..7 {
            h.update(None, Vec3::ZERO, rot, &[far], &[], false, &mut latch, 1.0);
        }
        assert!(h.lost && latch);
        h.update(None, Vec3::ZERO, rot, &[player(Vec3::new(0.0, 0.0, 50.0), false)], &[], false, &mut latch, 1.0);
        assert_eq!((h.countdown, h.distance), (7.5, 50.0));
    }

    fn car(state: u8) -> CarView {
        CarView { state, ..Default::default() }
    }

    #[test]
    fn the_class_announces_follows_warnings_and_picks() {
        let mut m = Hookmen::default();
        assert_eq!(m.handle(&[car(0), car(0)], false, 4), None);
        // A follow starts once.
        assert_eq!(m.handle(&[car(0), car(2)], false, 4), Some(Outcome::Follow(1)));
        assert_eq!(m.handle(&[car(0), car(2)], false, 4), None);
        assert!(m.busy(&[car(0)]));
        // Countdown 4.4 → warning 3, then 2 (the number), then back in range.
        let mut c = CarView { state: 2, counting: true, countdown: 4.4, ..Default::default() };
        assert_eq!(m.handle(&[c], false, 4), Some(Outcome::CatchUp(3)));
        assert_eq!(m.handle(&[c], false, 4), None);
        c.countdown = 2.0;
        assert_eq!(m.handle(&[c], false, 4), Some(Outcome::Warning(2)));
        assert_eq!(m.handle(&[car(2)], false, 4), Some(Outcome::KeepUp));
        assert_eq!(m.warning, 0);
        // Done near the player: made.
        assert_eq!(m.handle(&[CarView { state: 3, near: true, ..Default::default() }], false, 4), Some(Outcome::FollowMade(0)));
        // Lost.
        let mut m = Hookmen { followed: Some(0), ..Default::default() };
        assert_eq!(m.handle(&[CarView { state: 2, lost: true, ..Default::default() }], false, 4), Some(Outcome::Lost(0)));
        assert_eq!(m.followed, None);
        // A race to the start, the hookman there first once; a plain pick.
        let mut m = Hookmen::default();
        assert_eq!(m.handle(&[car(4)], false, 4), Some(Outcome::RaceToStart(0)));
        assert_eq!(m.handle(&[car(4)], false, 4), None);
        assert_eq!(m.handle(&[car(5)], false, 4), Some(Outcome::HookmanThere(0)));
        assert_eq!(m.handle(&[car(5)], false, 4), None);
        assert_eq!(Hookmen::default().handle(&[car(6)], false, 4), Some(Outcome::Pick(0)));
        assert_eq!(Hookmen::default().handle(&[car(6)], true, 4), None);
    }
}

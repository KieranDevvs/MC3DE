//! The AI racers' driving in the races without a route: capture the flag and trial (race types 10 / 11: the path class
//! FUN_004131B8, vtable 0x631358), bomb tag (15: FUN_0040FED0, 0x631240) and paint (20: FUN_00414460, 0x6313D0);
//! opponent-ai.md "The flag, bomb and paint racers". The flag classes pick a target each path frame (FUN_00413958 /
//! FUN_004105B8, two flags FUN_00413598 / FUN_00410328), drive to it by the chase (behaviour 5) and, within 50 m, the
//! engage behaviour (6, flags 1), and have a way out when stuck or below a ramp (FUN_00413D90 / FUN_00410A68).

use crate::cop::{self, ChasePlanner, CopCar, CopDrive, Goal, Target};
use crate::ctf::Ctf;
use crate::paint::{Paint, Record};
use crate::race::Checkpoint;
use glam::Vec3;
use mc3_assets::roadgraph::RoadGraph;

/// One vehicle of the vehicle list (DAT_0070E584), as the target pick reads it.
#[derive(Clone, Copy, Debug)]
pub struct Vehicle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub z_row: Vec3,
    /// Vehicle +0x30.
    pub team: i32,
    /// FUN_002DB4A0(holder) = 4.
    pub stealth: bool,
    /// Another flag racer's current target point, when it has one (path +0x1C4, vt+0x30); None for the players.
    pub target: Option<Vec3>,
}

/// Path +0x1C4.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    /// The path's own target object +0x1D0 (vtable 0x6312B8; its position +0x204).
    Point,
    /// A vehicle, by its place in the list.
    Vehicle(usize),
}

#[derive(Clone, Debug)]
pub struct FlagAi {
    pub aim: Option<Aim>,
    /// +0x204.
    point: Vec3,
    /// +0x174: 5 the chase, 6 the engage behaviour (flags 1).
    pub behaviour: u8,
    /// Path +8 = 5: the bomb tag class.
    pub bomb: bool,
    /// Bomb tag's +0x220: the time until a carrier in Stealth is looked up again.
    hidden: f32,
    planner: ChasePlanner,
    remembered: Option<(Vec3, Vec3)>,
    /// +0x220 the way out's time left, +0x224 its point, +0x230 it looks for a ramp.
    out_time: f32,
    out_point: Vec3,
    climb: bool,
}

impl Default for FlagAi {
    /// The reset FUN_004132C8 (bomb tag's FUN_0040FFC8).
    fn default() -> FlagAi {
        FlagAi { aim: None, point: Vec3::ZERO, behaviour: 5, bomb: false, hidden: 0.0, planner: ChasePlanner::default(), remembered: None, out_time: -1.0, out_point: Vec3::ZERO, climb: false }
    }
}

impl FlagAi {
    pub fn new(bomb: bool) -> FlagAi {
        FlagAi { bomb, ..Default::default() }
    }

    /// vt+0x44 FUN_00413958 / FUN_004105B8 (without the personality reactions FUN_003FC940 at its end): the target and
    /// behaviour for racer `me` of `list`. True: bomb tag's nitro request FUN_003FB8C0.
    pub fn pick(&mut self, c: &Ctf, me: usize, list: &[Vehicle], dt: f32) -> bool {
        let Some(mine) = list.get(me) else { return false };
        if self.bomb {
            self.pick_bomb(c, me, list, dt)
        } else {
            self.pick_flag(c, me, mine.pos, list);
            false
        }
    }

    fn pick_flag(&mut self, c: &Ctf, me: usize, pos: Vec3, list: &[Vehicle]) {
        let mine = &list[me];
        // The racer's team, 0 without teams (session +0x24).
        let team = if c.teams_on { mine.team } else { 0 };
        if 1 < c.flag_count {
            return self.pick_of_two(c, me, pos, list, mine.team);
        }
        if c.carried(me).is_some() {
            // Its base: the one base, or with session +0x28 its team's.
            let base = if c.mode == 0 { 0 } else { team.clamp(0, 2) as usize };
            return self.drive_to(c.bases[base]);
        }
        let flag = &c.flags[0];
        if flag.on_ground {
            return self.drive_to(flag.pos);
        }
        self.aim = None;
        if let Some((k, carrier)) = flag.carrier.and_then(|k| Some((k, list.get(k)?))) {
            if c.teams_on && carrier.team == team {
                self.rival(pos, list, team);
            } else {
                self.follow(k, list);
            }
        }
        self.select(pos, list);
    }

    /// FUN_00413598: two or more flags, each slot indexed by its team.
    fn pick_of_two(&mut self, c: &Ctf, me: usize, pos: Vec3, list: &[Vehicle], team: i32) {
        let own = team.clamp(0, 2) as usize;
        let other = if own == 2 { 1 } else { 2 };
        if c.carried(me).is_some() {
            return self.drive_to(c.bases[own]);
        }
        self.aim = None;
        let carrier = |k: usize| c.flags[k].carrier.and_then(|i| Some((i, list.get(i)?)));
        if !c.flags[own].on_ground {
            if let Some((k, v)) = carrier(own) {
                if v.team == team || 1 < self.chasers(c, me, pos, list, v.pos, team) {
                    if c.flags[other].on_ground {
                        self.drive_to(c.flags[other].pos);
                    } else {
                        self.rival(pos, list, team);
                    }
                } else {
                    self.follow(k, list);
                }
            }
        } else if c.flags[other].on_ground {
            // Both on the ground: its own flag when that is the nearer and away from its base, else the other. The
            // behaviour stays.
            let (a, b) = (c.flags[own].pos, c.flags[other].pos);
            let nearer = (pos - a).length_squared() < (pos - b).length_squared();
            self.point = if nearer && 40.0 < (a - c.bases[own]).length_squared() { a } else { b };
            self.aim = Some(Aim::Point);
            return;
        } else if let Some((k, v)) = carrier(other)
            && !v.stealth
        {
            self.aim = Some(Aim::Vehicle(k));
            self.rival(pos, list, team);
        }
        self.select(pos, list);
    }

    /// FUN_004105B8 (one flag) and FUN_00410328 (two or more).
    fn pick_bomb(&mut self, c: &Ctf, me: usize, list: &[Vehicle], dt: f32) -> bool {
        let (pos, vel) = (list[me].pos, list[me].vel);
        let two = 1 < c.flag_count;
        // With one flag the team is 0 without teams (session +0x24); with two it is used as it is.
        let team = if c.teams_on || two { list[me].team } else { 0 };
        let own = team.clamp(0, 2) as usize;
        let other = if own == 2 { 1 } else { 2 };
        let slot = if two { own } else { 0 };
        if c.carried(me).is_some() {
            self.drive_to(c.bases[own]);
            return false;
        }
        let carrier = |k: usize| c.flags[k].carrier.filter(|i| *i < list.len());
        if c.flags[slot].on_ground {
            match carrier(other) {
                // Its own flag, unless only the other is carried: then that carrier, or a rival.
                Some(k) if two && !c.flags[other].on_ground => {
                    self.aim = Some(Aim::Vehicle(k));
                    self.rival(pos, list, team);
                }
                _ => {
                    self.drive_to(c.flags[slot].pos);
                    return false;
                }
            }
        } else if let Some(k) = carrier(slot) {
            let v = &list[k];
            if two {
                self.aim = Some(Aim::Vehicle(k));
                if v.stealth {
                    // Looked up every 2 s.
                    self.hidden -= dt;
                    if self.hidden < 0.0 {
                        self.hidden = 2.0;
                        self.point = v.pos;
                    }
                    self.aim = Some(Aim::Point);
                } else {
                    self.hidden = 0.0;
                }
                let at = self.target(list).map_or(v.pos, |t| t.pos);
                // This racer's target is already `at`, so it counts itself (unless within 1 m: d against d²).
                let alone = (pos - at).length();
                let chasers = self.chasers(c, me, pos, list, at, team) + usize::from(alone < 10000.0 && alone < alone * alone);
                if c.teams_on && 1 < chasers && c.flags[other].on_ground {
                    self.drive_to(c.flags[other].pos);
                }
            } else {
                // The point is set to the carrier's position before its Stealth is looked at, so it always follows.
                self.point = v.pos;
                self.aim = Some(Aim::Point);
                if c.teams_on && v.team == team {
                    self.rival(pos, list, team);
                }
            }
        }
        // FUN_00410090: within 50 m, heading within 0.1 rad of the target, also a nitro request.
        self.select(pos, list);
        let Some(t) = self.target(list).filter(|_| self.behaviour == 6) else { return false };
        let to = t.pos - pos;
        let l = (vel.length_squared() * to.length_squared()).sqrt();
        l == 0.0 || (vel.dot(to) / l).clamp(-1.0, 1.0).acos() < 0.1
    }

    /// FUN_00413B38 (bomb tag's FUN_00410810): the flag racers (of `team`, with teams) whose target stands exactly at `at` and whose distance to
    /// it is below this racer's squared distance (the game compares the two as they are) and 10,000.
    fn chasers(&self, c: &Ctf, me: usize, pos: Vec3, list: &[Vehicle], at: Vec3, team: i32) -> usize {
        let mine = (pos - at).length_squared();
        list.iter()
            .enumerate()
            .filter(|(i, v)| {
                let d = (v.pos - at).length();
                *i != me && (!c.teams_on || v.team == team) && v.target == Some(at) && d < 10000.0 && d < mine
            })
            .count()
    }

    fn drive_to(&mut self, point: Vec3) {
        self.point = point;
        self.aim = Some(Aim::Point);
        self.switch(5);
    }

    /// The point target at the carrier's position; it stays where it was while the carrier has Stealth.
    fn follow(&mut self, k: usize, list: &[Vehicle]) {
        if !list[k].stealth {
            self.point = list[k].pos;
        }
        self.aim = Some(Aim::Point);
    }

    /// FUN_00413438: the first vehicle of another team without Stealth, or the first later one within 100 m.
    fn rival(&mut self, pos: Vec3, list: &[Vehicle], team: i32) {
        let mut open = list.iter().enumerate().filter(|(_, v)| !v.stealth && v.team != team);
        let Some((first, _)) = open.next() else { return };
        let near = open.find(|(_, v)| (v.pos - pos).length_squared() < 10000.0);
        self.aim = Some(Aim::Vehicle(near.map_or(first, |(i, _)| i)));
    }

    /// FUN_00413360: the engage behaviour within 50 m of the target, else the chase.
    fn select(&mut self, pos: Vec3, list: &[Vehicle]) {
        let near = self.target(list).is_some_and(|t| (pos - t.pos).length_squared() < 2500.0);
        self.switch(if near { 6 } else { 5 });
    }

    /// FUN_003FC380: the chase's enter (FUN_0040B840) resets its planner.
    fn switch(&mut self, behaviour: u8) {
        if self.behaviour != behaviour && behaviour == 5 {
            self.planner.reset();
        }
        self.behaviour = behaviour;
    }

    /// The target's matrix and velocity. The point object's rows and velocity are zero (FUN_0041C310).
    pub fn target(&self, list: &[Vehicle]) -> Option<Target> {
        match self.aim? {
            Aim::Point => Some(Target { pos: self.point, vel: Vec3::ZERO, z_row: Vec3::ZERO }),
            Aim::Vehicle(k) => list.get(k).map(|v| Target { pos: v.pos, vel: v.vel, z_row: v.z_row }),
        }
    }

    /// The path frame's goal (vt+0x14 FUN_003FA988), then vt+0x48 FUN_00413D90. `gave_up`: takes the
    /// recovery monitor's give-up (FUN_0040F760). `ray(from, to)`: the first hit on
    /// any body (list mask 0xF), (fraction, the normal's y).
    pub fn drive(&mut self, g: Option<&RoadGraph>, me: &CopCar, list: &[Vehicle], gave_up: &mut dyn FnMut() -> bool, dt: f32, ray: &dyn Fn(Vec3, Vec3) -> Option<(f32, f32)>) -> CopDrive {
        let target = self.target(list);
        let drive = match &target {
            None => CopDrive::Stop,
            Some(t) if self.behaviour == 6 => cop::engage_goal(me.pos, me.speed, me.rot.z_axis, t, 1, 1.0).map_or(CopDrive::Stop, CopDrive::Goal),
            Some(t) => cop::chase_drive(&mut self.planner, &mut self.remembered, g, me, t),
        };
        self.way_out(drive, target, me, gave_up, dt, ray)
    }

    fn way_out(&mut self, drive: CopDrive, target: Option<Target>, me: &CopCar, gave_up: &mut dyn FnMut() -> bool, dt: f32, ray: &dyn Fn(Vec3, Vec3) -> Option<(f32, f32)>) -> CopDrive {
        let mut fresh = false;
        if self.out_time <= 0.0
            && let Some(t) = target
        {
            let to = t.pos - me.pos;
            let d = (to.x * to.x + to.z * to.z).sqrt();
            if d < 50.0 && 2.5 < to.y && 0.5 < to.y / d {
                (self.climb, fresh, self.out_time) = (true, true, 6.0);
            }
        }
        if self.out_time <= 0.0 && gave_up() {
            self.out_time = 17.0;
        }
        if self.out_time <= 0.0 {
            return drive;
        }
        if !self.climb || fresh {
            self.out_point = open_way(me.pos, self.climb, ray);
        }
        self.out_time -= dt;
        if self.out_time <= 0.0 {
            self.climb = false;
        }
        // FUN_003FDAE8: the goal cleared, its speed scale 1 and floor 0.
        CopDrive::Goal(Goal { point: self.out_point, dir: (self.out_point - me.pos).normalize_or_zero(), speed: 1.0, floor: 0.0 })
    }
}

/// The search of FUN_00413D90: 13 rays of 150 m round the car, the end point of the longest; with `climb` a hit on a
/// slope (normal y between 0.5 and 0.91) counts as 300 − its distance.
fn open_way(pos: Vec3, climb: bool, ray: &dyn Fn(Vec3, Vec3) -> Option<(f32, f32)>) -> Vec3 {
    const LENGTH: f32 = 150.0;
    let from = pos + Vec3::Y;
    let (mut best, mut at) = (-1e8f32, Vec3::ZERO);
    for k in 0..13 {
        let a = k as f32 * std::f32::consts::TAU / 13.0;
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        let length = match ray(pos, from + dir * LENGTH) {
            None => LENGTH,
            Some((t, normal_y)) => {
                let d = t * LENGTH;
                if climb && 0.5 < normal_y && normal_y < 0.91 { 300.0 - d } else { d }
            }
        };
        if best < length {
            (best, at) = (length, from + dir * length);
        }
    }
    at
}

/// A paint racer: the chase (its lead off and done test on) at the checkpoint it claimed.
#[derive(Clone, Debug, Default)]
pub struct PaintAi {
    /// +0x1D8 / +0x1DC.
    pub target: Option<usize>,
    chase: crate::hookman::PointChase,
}

impl PaintAi {
    /// vt+0x44 FUN_00414838: the target is dropped once it has the racer's team, and picked again without one or when
    /// it lost its claim (a paint clears it).
    pub fn pick(&mut self, p: &mut Paint, team: i32, pos: Vec3, checkpoints: &[Checkpoint]) {
        if self.target.is_some_and(|k| p.records.get(k).is_none_or(|r| r.team == team)) {
            self.target = None;
        }
        if self.target.is_some_and(|k| !open(&p.records[k], team, false)) {
            return;
        }
        // FUN_004145F8: the nearest open checkpoint no team mate claimed, else the nearest open one; then its claim.
        let nearest = |claimed: bool| {
            let mut best = (None, f32::MAX);
            for (k, (r, c)) in p.records.iter().zip(checkpoints).enumerate() {
                let d = (c.position - pos).length_squared();
                if open(r, team, claimed) && d < best.1 {
                    best = (Some(k), d);
                }
            }
            best.0
        };
        self.target = nearest(false).or(self.target).or_else(|| nearest(true));
        if let Some(k) = self.target {
            if let Some(c) = p.records[k].claims.get_mut(team as usize) {
                *c = true;
            }
            self.chase.retarget(checkpoints[k].position, checkpoints[k].range);
        }
    }

    pub fn drive(&mut self, g: Option<&RoadGraph>, me: &CopCar) -> CopDrive {
        if self.target.is_none() { CopDrive::Stop } else { self.chase.drive(g, me) }
    }
}

/// FUN_003EB4C8: the record can be painted by `team` (not its own, not blinking) and, unless `claimed`, no racer of the
/// team is on its way.
fn open(r: &Record, team: i32, claimed: bool) -> bool {
    (claimed || !r.claims.get(team as usize).copied().unwrap_or(false)) && r.timer <= 0.0001 && r.team != team
}

/// The path of an AI racer in these races.
#[derive(Clone, Debug)]
pub enum RulesAi {
    Flag(FlagAi),
    Paint(PaintAi),
}

impl RulesAi {
    /// For the race type (DAT_00711560), if it gives its racers one of these classes.
    pub fn new(race_type: usize) -> Option<RulesAi> {
        match race_type {
            10 | 11 => Some(RulesAi::Flag(FlagAi::new(false))),
            15 => Some(RulesAi::Flag(FlagAi::new(true))),
            20 => Some(RulesAi::Paint(PaintAi::default())),
            _ => None,
        }
    }

    /// The chase planner's route, driven for `CopDrive::Route`.
    pub fn route_mut(&mut self) -> &mut Option<crate::ai_route::AiRoute> {
        match self {
            RulesAi::Flag(f) => &mut f.planner.route,
            RulesAi::Paint(p) => p.chase.route_mut(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, team: i32) -> Vehicle {
        Vehicle { pos: Vec3::new(x, 0.0, 0.0), vel: Vec3::ZERO, z_row: Vec3::Z, team, stealth: false, target: None }
    }

    fn ctf(teams: bool, n: usize, mode: i32, bomb: bool) -> Ctf {
        let table = [crate::ctf::Entry { flag: Vec3::X * 500.0, base: Vec3::X * -500.0, far: Vec3::ZERO }; 2];
        let mut c = Ctf::new(table.to_vec(), n, 3, bomb, mode, (0..n as i32).map(|i| if teams { 1 + i % 2 } else { 0 }).collect(), teams);
        c.bases = [Vec3::X * -500.0, Vec3::X * -600.0, Vec3::X * -700.0];
        c.flags[0].pos = Vec3::X * 500.0;
        c.flags[0].on_ground = true;
        c
    }

    #[test]
    fn one_flag() {
        let mut c = ctf(false, 3, 0, false);
        let mut list = vec![at(0.0, 0), at(100.0, 0), at(130.0, 0)];
        let mut f = FlagAi::new(false);
        f.pick(&c, 1, &list, 0.1);
        assert_eq!((f.aim, f.point, f.behaviour), (Some(Aim::Point), Vec3::X * 500.0, 5));
        // Carried 30 m away: engage it where it is.
        c.flags[0].on_ground = false;
        c.flags[0].carrier = Some(2);
        f.pick(&c, 1, &list, 0.1);
        assert_eq!((f.point, f.behaviour), (list[2].pos, 6));
        // In Stealth the point stays.
        list[2].stealth = true;
        list[2].pos.x = 400.0;
        f.pick(&c, 1, &list, 0.1);
        assert_eq!((f.point.x, f.behaviour), (130.0, 6));
        list[2].stealth = false;
        f.pick(&c, 1, &list, 0.1);
        assert_eq!((f.point.x, f.behaviour), (400.0, 5));
        // Carrying: to the base.
        c.flags[0].carrier = Some(1);
        f.pick(&c, 1, &list, 0.1);
        assert_eq!((f.point, f.behaviour), (c.bases[0], 5));
    }

    #[test]
    fn team_mate_carries() {
        let mut c = ctf(true, 5, 0, false);
        c.flags[0].on_ground = false;
        c.flags[0].carrier = Some(3);
        // Racer 1 (team 2), carrier 3 (team 2): the rivals are 0, 2 and 4; 4 is the later one within 100 m.
        let list = vec![at(300.0, 1), at(0.0, 2), at(-200.0, 1), at(10.0, 2), at(60.0, 1)];
        let mut f = FlagAi::new(false);
        f.pick(&c, 1, &list, 0.1);
        assert_eq!((f.aim, f.behaviour), (Some(Aim::Vehicle(4)), 5));
    }

    #[test]
    fn bomb_nitro() {
        let mut c = ctf(false, 2, 0, true);
        c.flags[0].on_ground = false;
        c.flags[0].carrier = Some(0);
        let mut list = vec![at(30.0, 0), at(0.0, 0)];
        list[1].vel = Vec3::X * 10.0;
        let mut f = FlagAi::new(true);
        assert!(f.pick(&c, 1, &list, 0.1));
        assert_eq!(f.behaviour, 6);
        list[1].vel = Vec3::Z * 10.0;
        assert!(!f.pick(&c, 1, &list, 0.1));
        // A hidden carrier is still followed with one flag.
        list[0].stealth = true;
        list[0].pos.x = 90.0;
        f.pick(&c, 1, &list, 0.1);
        assert_eq!((f.point.x, f.behaviour), (90.0, 5));
    }

    #[test]
    fn way_out() {
        let me = CopCar { pos: Vec3::ZERO, rot: glam::Mat3::IDENTITY, vel: Vec3::ZERO, speed: 0.0, steer: 0.0, width: 1.0, length: 2.0 };
        let mut f = FlagAi::new(false);
        // Walls everywhere but along +x; given up: 17 s to the open side.
        let walls = |_: Vec3, b: Vec3| (b.x < 149.0).then_some((0.1, 0.0));
        let mut once = true;
        let d = f.drive(None, &me, &[], &mut || std::mem::take(&mut once), 1.0, &walls);
        let CopDrive::Goal(g) = d else { panic!("{d:?}") };
        assert!((g.point - Vec3::new(150.0, 1.0, 0.0)).length() < 1e-3 && g.speed == 1.0);
        for _ in 0..16 {
            assert!(matches!(f.drive(None, &me, &[], &mut || false, 1.0, &walls), CopDrive::Goal(_)));
        }
        assert_eq!(f.drive(None, &me, &[], &mut || false, 1.0, &walls), CopDrive::Stop);
        // A target above a ramp: the slope wins over the open side.
        (f.aim, f.point) = (Some(Aim::Point), Vec3::new(10.0, 8.0, 0.0));
        let ramp = |_: Vec3, b: Vec3| (b.x < -140.0).then_some((0.2, 0.8));
        let CopDrive::Goal(g) = f.drive(None, &me, &[], &mut || false, 1.0, &ramp) else { panic!() };
        assert!(g.point.x < -200.0, "{:?}", g.point);
    }

    #[test]
    fn paint_claims() {
        let cp = |x: f32| Checkpoint { position: Vec3::X * x, height: 8.0, radius: 15.0, range: 11.0 };
        let cps = [cp(0.0), cp(50.0), cp(200.0)];
        let mut p = Paint::new(3, 100, false, vec![0, 1, 1], 1);
        let (mut a, mut b) = (PaintAi::default(), PaintAi::default());
        a.pick(&mut p, 1, Vec3::ZERO, &cps);
        b.pick(&mut p, 1, Vec3::ZERO, &cps);
        assert_eq!((a.target, b.target), (Some(0), Some(1)));
        // Painted by its team: the next open one nobody claimed.
        p.paint(1.0, 0, 1, 1);
        a.pick(&mut p, 1, Vec3::ZERO, &cps);
        assert_eq!(a.target, Some(2));
        // All claimed: a third racer takes the nearest all the same.
        let mut d = PaintAi::default();
        d.pick(&mut p, 1, Vec3::ZERO, &cps);
        assert_eq!(d.target, Some(1));
    }
}

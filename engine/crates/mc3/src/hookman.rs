//! The career cruise's hookman driver (record type 1 → FUN_003FDB60, path vtable 0x630E28; race.md "Career cruise:
//! the hookman cars"). Ported: the reset FUN_003FE530 and state 0, the patrol along the hookman-cruise route with
//! behaviour 4 (FUN_0040DCA8: the route-walk point vt+0x28 = FUN_003FE650 → FUN_0040DEA8 in state 0, as the cop's
//! state 3). The flash test and states 1..6 (follow, race to the start) are open (G-04).

use glam::Vec3;
use mc3_assets::race::Route;
use mc3_assets::roadgraph::RoadGraph;

use crate::ai_route::RouteWalk;
use crate::cop::{self, CopCar, CopDrive, Goal, Neighbour};

/// The hookman driver's state.
#[derive(Clone, Debug)]
pub struct HookmanAi {
    /// +0x1CC: 0 cruising (no target), 1..3 following, 4 / 5 racing to the start, 6 picked.
    pub state: u8,
    /// The current behaviour (+0x174): 0 stop, 4 the route walk.
    pub behaviour: u8,
    /// +0x1E4 (FUN_003E8A64): 0 follow, 1 race to the start, 2 a plain pick; +0x224 the start point.
    #[allow(dead_code)] // read by the flash test (open, G-04)
    pub mode: u8,
    #[allow(dead_code)]
    pub point: Option<Vec3>,
    /// +0x1D4: the hookman-cruise route's walk (record +0x50; its laps the race's), the current route +0x10.
    pub walk: Option<RouteWalk>,
    /// Behaviour 4's lane (+0x10, a road-graph segment).
    pub lane: Option<u16>,
    /// The behaviour's enter waits for the first step (it needs the road graph, the car and a draw).
    pending: bool,
}

impl HookmanAi {
    /// FUN_003FDB60 and the race start's reset (vt+0x10 FUN_003FDD28 → FUN_003FE530): state 0 on the cruise route
    /// (its walk reset, FUN_00407D80), behaviour 4 when the route has waypoints (route +6, `numWaypoints`) else 0.
    pub fn new(route: Option<(Route, i32)>, mode: u8, point: Option<Vec3>) -> HookmanAi {
        let walk = route.map(|(r, laps)| RouteWalk::new(r, laps));
        let patrol = walk.as_ref().is_some_and(|w| w.route.start() != 0);
        HookmanAi { state: 0, behaviour: if patrol { 4 } else { 0 }, mode, point, walk, lane: None, pending: patrol }
    }

    /// The route-walk point (FUN_0040DEA8): the current node's intersection centre (road +0x08), y 0.
    fn walk_point(&self, g: &RoadGraph) -> Option<Vec3> {
        let w = self.walk.as_ref()?;
        let node = w.route.nodes.get(w.current()?)?;
        let c = g.roads.get(node.road as usize)?.unknown_08;
        Some(Vec3::new(c[0], 0.0, c[1]))
    }

    /// The path frame (vt+0x14 FUN_003FDD78 → FUN_003FA988) for state 0: behaviour 4's enter (FUN_0040DCE0: the walk
    /// steps on with a draw, then the lane toward its point) on the first step, then its goal (FUN_0040D140 while
    /// FUN_0040DF10 runs), as the cop's patrol (`cop::cruise4_advance`, `cop::cruise_goal`); else the stop.
    pub fn step(&mut self, g: Option<&RoadGraph>, me: &CopCar, neighbours: &[Neighbour], rand01: &mut dyn FnMut() -> f32) -> CopDrive {
        let Some(g) = g else { return CopDrive::Stop };
        if std::mem::take(&mut self.pending) {
            if let Some(w) = &mut self.walk {
                w.advance(rand01());
            }
            let point = self.walk_point(g).unwrap_or(Vec3::ZERO);
            self.lane = cop::cruise_lane_toward(g, me.pos, point);
        }
        if self.state != 0 || self.behaviour != 4 {
            return CopDrive::Stop;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reset_patrols_a_route_with_waypoints() {
        let h = HookmanAi::new(None, 2, None);
        assert_eq!((h.state, h.behaviour), (0, 0));
        let mut r = Route::default();
        r.nodes.push(Default::default());
        r.nodes.push(Default::default());
        assert_eq!(HookmanAi::new(Some((r.clone(), 1)), 0, None).behaviour, 0);
        r.nodes.push(Default::default());
        let h = HookmanAi::new(Some((r, 1)), 0, None);
        assert_eq!((h.state, h.behaviour, h.pending), (0, 4, true));
    }
}

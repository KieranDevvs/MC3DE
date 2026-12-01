//! Roadside debris (FUN_001CE108 manager, FUN_001CEED0 spawner; docs/formats/particles.md "Roadside debris"):
//! paper / leaf quads kicked up along the `<city>_trash.ait` rails by passing cars and blown in ambiently.
#![allow(dead_code)]

use crate::lightrig::{LightGrid, RigParams, debris_node_color};
use crate::particles::{PaperParams, PaperSystem, Ptx};
use crate::sound::GameRand;
use glam::Vec3;
use mc3_assets::reflector::Reflectors;

/// A car as the spawner sees it (vehicle list DAT_0070E584): position (body matrix +0x34) and speed (m/s, body
/// +0xB0).
#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub position: Vec3,
    pub speed: f32,
}

pub struct RoadsideDebris {
    pub rails: Reflectors,
    /// Node colours as bytes (r, g, b), from the light rig (FUN_001CEBE8; 0x80 before lighting).
    pub node_colors: Vec<[u8; 3]>,
    /// Per-rail spawn carry byte (rail +5).
    carry: Vec<u8>,
    /// `ground_particle_trash_<c>` (+0x30) and `ground_particle_leaves_<c>` (+0x34).
    pub trash: Ptx,
    pub leaves: Ptx,
    pub papers: PaperSystem,
}

impl RoadsideDebris {
    /// FUN_001CE108 / FUN_001CE558: the rails, both tunes and a 64-particle paper system.
    pub fn new(rails: Reflectors, trash: Ptx, leaves: Ptx) -> RoadsideDebris {
        let n = rails.nodes.len();
        let r = rails.rails.len();
        RoadsideDebris {
            rails,
            node_colors: vec![[0x80; 3]; n],
            carry: vec![0; r],
            trash,
            leaves,
            papers: PaperSystem::new(PaperParams::city_trash(), 64),
        }
    }

    /// FUN_001CEBE8 for every node: 0.15 × (the rig's three colours) + 0.4 × ambient, stored as bytes.
    pub fn light_nodes(&mut self, grid: &LightGrid, params: &RigParams) {
        for (i, node) in self.rails.nodes.iter().enumerate() {
            let c = debris_node_color(&grid.rig(params, node.position, 1.0, 3));
            self.node_colors[i] = [(c.x * 255.0) as i32 as u8, (c.y * 255.0) as i32 as u8, (c.z * 255.0) as i32 as u8];
        }
    }

    fn color(&self, node: usize) -> Vec3 {
        let c = self.node_colors[node];
        Vec3::new(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0)
    }

    /// FUN_001CEED0 pass 1 (spawning) then FUN_001F18A0 (the paper update, FUN_001CEE90). `player` is the camera's
    /// target car position; `visible(centre, radius)` stands for the frustum tests FUN_00531710 / FUN_0039E8E0.
    pub fn update(&mut self, dt: f32, player: Vec3, cars: &[Car], visible: impl Fn(Vec3, f32) -> bool, rand: &mut GameRand) {
        let unit = 1.0 / 256.0;
        for ri in 0..self.rails.rails.len() {
            let rail = self.rails.rails[ri];
            let (a, b) = (self.rails.nodes[rail.start as usize].position, self.rails.nodes[rail.end as usize].position);
            let len = a.distance(b);
            let mid = (a + b) * 0.5;
            if player.distance(mid) - len * 0.5 >= 200.0 || !visible(mid, len * 0.5) {
                continue;
            }
            let dir = (b - a).normalize_or_zero();
            let side = Vec3::new(-dir.z, 0.0, dir.x);
            let width = rail.lane_width_q as f32 * unit * 10.0;
            let density = rail.speed_limit_q as f32 * unit;
            let yellow = !rail.white;
            let nearer = |p: Vec3| if p.distance_squared(a) < p.distance_squared(b) { rail.start } else { rail.end };
            for car in cars {
                if car.position.distance(mid) - len * 0.5 >= 0.0 {
                    continue;
                }
                // The rail-local position (inverse of the rail frame); the game compares without abs().
                let rel = car.position - mid;
                let (lx, lz) = (rel.dot(side), rel.dot(dir));
                let mph = car.speed * 2.237;
                if !(lx < width * 0.5 && lz < len * 0.5 && mph > 0.05) {
                    continue;
                }
                let k = ((mph - 50.0) / 60.0).clamp(0.0, 1.0);
                let r = rand.next() as f32 * (1.0 / 32768.0);
                if r <= density * 0.75 * k {
                    let mut ptx = if yellow { self.leaves.clone() } else { self.trash.clone() };
                    ptx.velocity = Vec3::new(0.0, k * 5.0, 0.0);
                    ptx.position_var = Vec3::new(1.5, 0.0, 1.5);
                    let c = self.color(nearer(car.position) as usize);
                    self.papers.spawn(&ptx, car.position, c, rand);
                }
            }
            let n = len * width * density * dt * 0.015 + self.carry[ri] as f32 * unit;
            let whole = n as i32;
            self.carry[ri] = ((n - whole as f32) * 255.0) as i32 as u8;
            for _ in 0..whole {
                let u = rand.next() as f32 * (1.0 / 32768.0) - 0.5;
                let v = rand.next() as f32 * (1.0 / 32768.0) - 0.5;
                let p = mid + side * (u * width) + dir * (v * len);
                let c = self.color(nearer(p) as usize);
                let ptx = if yellow { &self.leaves } else { &self.trash };
                self.papers.spawn(ptx, p, c, rand);
            }
        }
        self.papers.update(dt, rand);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;

    fn rails() -> Reflectors {
        Reflectors::parse("Nodes 2\n{\nNode 0\n{\nPosition 0 0 0\nNormal 0 0 1\n}\nNode 1\n{\nPosition 0 0 40\nNormal 0 0 1\n}\n}\nRails 1\n{\nRail 0\n{\nPedRail 0\nColor white\nNoTraffic 0\nLaneWidth 10\nSpeedLimit 0.5\nRoad r\nStartNode 0\nEndNode 1\n}\n}\n").unwrap()
    }

    #[test]
    fn ambient_spawn_rate_and_carry() {
        let trash = Ptx { radius_birth: Vec2::splat(0.4), life: 5.0, life_var: 0.0, start_tile: 16, end_tile: 18, ..Ptx::default() };
        let mut d = RoadsideDebris::new(rails(), trash.clone(), trash);
        let mut rand = GameRand::new(9);
        // L 40 × W (255/256·10) × D (127/256) × 0.015 per second ≈ 2.95 / s: 60 frames of 1/60 s.
        for _ in 0..60 {
            d.update(1.0 / 60.0, Vec3::ZERO, &[], |_, _| true, &mut rand);
        }
        let n = d.papers.particles.len();
        assert!((2..=3).contains(&n), "{n}");
        // Out of range (> 200 m) nothing spawns.
        let mut far = RoadsideDebris::new(rails(), d.trash.clone(), d.leaves.clone());
        far.update(10.0, Vec3::new(0.0, 0.0, 1000.0), &[], |_, _| true, &mut rand);
        assert!(far.papers.particles.is_empty());
    }
}

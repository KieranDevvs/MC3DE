//! The car's fluid object (car +0x0C; vtable 0x628188 over the base class 0x625410): a car that has touched deep
//! water (a surface FUN_001BBB20 calls deadly) sinks through it, held by the lift and drag on a 4 × 4 × 4 grid of points over its bound's box.
//! docs/formats/vehicle-physics.md "Fluid".

use glam::{Quat, Vec3};
use serde::Deserialize;

/// The fluid tune (car-sim tune +0x78, registration 0x30C89C).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct FluidTune {
    /// Drag per point, 1/s.
    pub damp: f32,
    /// Lift per point at the entry, m/s².
    pub buoyancy: f32,
    /// The lift never falls below this.
    pub min_buoyancy: f32,
    /// How fast the lift falls, m/s² per second.
    pub sink_rate: f32,
}

/// The object's state (+0x10 level, +0x320 lift, +0x328 lock). The in-fluid flag (+0x0C bit 0) is `Car::in_fluid`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Buoyancy {
    /// The surface height, taken at the entry.
    pub level: f32,
    pub lift: f32,
    /// Seconds before the car can enter fluid again (1 after a reset, FUN_0030C638).
    pub lock: f32,
}

impl Buoyancy {
    /// vt+0x18, FUN_0030C668: refused while the lock runs. Returns whether the car is now in fluid.
    pub fn enter(&mut self, tune: &FluidTune, level: f32) -> bool {
        // The handler writes the level before it asks (0x1BB5A8).
        self.level = level;
        if 0.0 < self.lock {
            return false;
        }
        self.lift = tune.buoyancy;
        true
    }

    /// vt+0x10, FUN_0030C638 (the car reset and the recoveries).
    pub fn reset(&mut self) {
        self.lock = 1.0;
    }

    /// vt+0x0C, FUN_00263570: the car's set-up FUN_0025EE00 gives the lift back in full.
    pub fn setup(&mut self, tune: &FluidTune) {
        self.lift = tune.buoyancy;
    }

    /// vt+0x14, FUN_0030C6B8: the lock runs down; in fluid the force and torque of FUN_002635C8, then the lift falls.
    pub fn step(&mut self, tune: &FluidTune, in_fluid: bool, b: &Floating, dt: f32) -> Option<(Vec3, Vec3)> {
        if 0.0 < self.lock {
            self.lock -= dt;
        }
        if !in_fluid || self.lift <= 0.0 {
            return None;
        }
        let r = b.forces(self.level, self.lift, tune.damp);
        self.lift = (self.lift - tune.sink_rate * dt).max(tune.min_buoyancy);
        Some(r)
    }
}

/// The body FUN_002635C8 works on.
pub struct Floating {
    pub mass: f32,
    /// The model origin and rotation.
    pub pos: Vec3,
    pub rot: Quat,
    /// The body's centre (body +0x84), its velocity and spin.
    pub centre: Vec3,
    pub lin: Vec3,
    pub ang: Vec3,
    /// The point the torque is taken about: the car's centre of mass (car +0x5C..+0x64) in the world.
    pub com: Vec3,
    /// The bound's box in model space (FUN_0025D950 +0x08 / +0x14).
    pub min: Vec3,
    pub max: Vec3,
}

impl Floating {
    /// FUN_00263480's grid, and FUN_002635C8's sum over the points at or below the level: mass · (lift · up − damp · v)
    /// each. The fluid's own velocity (+0x14) is always 0. Returns the force and torque.
    fn forces(&self, level: f32, lift: f32, damp: f32) -> (Vec3, Vec3) {
        let (mut force, mut torque) = (Vec3::ZERO, Vec3::ZERO);
        for i in 0..64 {
            let t = Vec3::new((i / 16) as f32, (i / 4 % 4) as f32, (i % 4) as f32) / 3.0;
            let p = self.pos + self.rot * (self.min + (self.max - self.min) * t);
            if level < p.y {
                continue;
            }
            let v = self.lin + self.ang.cross(p - self.centre);
            let f = (Vec3::Y * lift - v * damp) * self.mass;
            force += f;
            torque += (p - self.com).cross(f);
        }
        (force, torque)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUNE: FluidTune = FluidTune { damp: 0.25, buoyancy: 0.9, min_buoyancy: 0.5, sink_rate: 0.2 };

    fn body(y: f32, v: Vec3) -> Floating {
        Floating { mass: 1000.0, pos: Vec3::Y * y, rot: Quat::IDENTITY, centre: Vec3::Y * y, lin: v, ang: Vec3::ZERO, com: Vec3::Y * y, min: Vec3::new(-1.0, 0.42, -2.4), max: Vec3::new(1.0, 1.95, 2.4) }
    }

    /// Every point under water: 64 × (0.9 − 0.25 v) m/s²; none: nothing. The lift falls to its floor.
    #[test]
    fn points_below_the_level_lift_and_drag() {
        let mut b = Buoyancy::default();
        assert!(b.enter(&TUNE, 0.0));
        let (f, t) = b.step(&TUNE, true, &body(-5.0, Vec3::X * 4.0), 1.0).unwrap();
        assert!((f - Vec3::new(-64_000.0, 57_600.0, 0.0)).length() < 1.0, "{f}");
        assert!(t.length() < f.length());
        assert!((b.lift - 0.7).abs() < 1e-6);
        assert_eq!(b.step(&TUNE, true, &body(5.0, Vec3::ZERO), 5.0).unwrap().0, Vec3::ZERO);
        assert_eq!(b.lift, 0.5);
        b.setup(&TUNE);
        assert_eq!(b.lift, 0.9);
        assert!(b.step(&TUNE, false, &body(-5.0, Vec3::ZERO), 1.0).is_none());
    }

    /// A reset keeps the car out of fluid for a second.
    #[test]
    fn the_lock_refuses_the_entry() {
        let mut b = Buoyancy::default();
        b.reset();
        assert!(!b.enter(&TUNE, 0.0));
        b.step(&TUNE, false, &body(0.0, Vec3::ZERO), 1.0);
        assert!(b.enter(&TUNE, 0.0));
    }
}

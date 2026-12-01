//! Physics world (city collision) and the player car.
//!
//! Initial handling model: Rapier's ray-cast vehicle (V-01 decision: Rapier for rigid bodies and collision).
//! The game's own drivetrain/tyre model (checklist X-08 / V-02) replaces the force and grip logic later.

use anyhow::{Context, Result, bail};
use glam::{Mat4, Quat, Vec3};
use mc3_assets::Scene;
use rapier3d::control::{DynamicRayCastVehicleController, WheelTuning};
use rapier3d::prelude::*;

/// Driver inputs, already filtered (0..1 pedals, -1..1 steering; +1 = left).
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub handbrake: bool,
    pub reset: bool,
}

pub struct World {
    pub physics: PhysicsWorld,
}

impl World {
    /// Builds static colliders from every instance of a collision scene (exported by `mc3de collision`).
    pub fn new(collision: &Scene) -> Result<World> {
        let mut physics = PhysicsWorld::new();
        physics.integration_parameters.dt = 1.0 / 60.0;
        for inst in &collision.instances {
            let mut vertices = Vec::new();
            let mut indices = Vec::new();
            for p in &collision.meshes[inst.mesh].primitives {
                let base = vertices.len() as u32;
                vertices.extend(p.vertices.iter().map(|v| inst.transform.transform_point3(Vec3::from(v.position))));
                indices.extend(p.indices.chunks_exact(3).map(|t| [base + t[0], base + t[1], base + t[2]]));
            }
            if indices.is_empty() {
                continue;
            }
            let collider = ColliderBuilder::trimesh(vertices, indices).context("city trimesh")?.friction(1.0);
            physics.insert_collider(collider, None);
        }
        // The broad-phase BVH used by scene queries is built during a step.
        physics.step();
        Ok(World { physics })
    }

    /// Height of the ground below (x, z), casting down from `from_y`.
    pub fn ground_height(&self, x: f32, z: f32, from_y: f32) -> Option<f32> {
        let ray = Ray::new(Vec3::new(x, from_y, z), -Vec3::Y);
        self.physics.cast_ray(&ray, 2000.0, true, QueryFilter::default()).map(|(_, toi)| from_y - toi)
    }
}

/// One visual wheel: the instance indices it moves (tyre + rim) and its rest centre in car space.
struct WheelVisual {
    parts: Vec<usize>,
    centre: Vec3,
    front: bool,
}

pub struct Car {
    pub chassis: RigidBodyHandle,
    controller: DynamicRayCastVehicleController,
    wheels: Vec<WheelVisual>,
    /// Rest transforms of the car scene's instances (car space).
    rest: Vec<Mat4>,
    spawn: (Vec3, Quat),
    pub steer_angle: f32,
}

impl Car {
    /// Builds the car from its exported scene: body bounds -> chassis box; tyre instances -> wheels.
    pub fn new(world: &mut World, scene: &Scene, position: Vec3, heading: f32) -> Result<Car> {
        let is_tyre = |name: &str| name.contains("tire.ppf");
        let is_rim = |name: &str| name.contains("rim.ppf");

        // Instance bounds in car space.
        let bounds = |i: usize| {
            let inst = &scene.instances[i];
            let mut lo = Vec3::splat(f32::MAX);
            let mut hi = Vec3::splat(f32::MIN);
            for v in scene.meshes[inst.mesh].primitives.iter().flat_map(|p| &p.vertices) {
                let w = inst.transform.transform_point3(Vec3::from(v.position));
                lo = lo.min(w);
                hi = hi.max(w);
            }
            (lo, hi)
        };

        let mut body_lo = Vec3::splat(f32::MAX);
        let mut body_hi = Vec3::splat(f32::MIN);
        let mut tyres = Vec::new();
        for (i, inst) in scene.instances.iter().enumerate() {
            let (lo, hi) = bounds(i);
            if is_tyre(&inst.name) {
                tyres.push((i, (lo + hi) * 0.5, (hi.y - lo.y) * 0.5));
            } else if !is_rim(&inst.name) {
                body_lo = body_lo.min(lo);
                body_hi = body_hi.max(hi);
            }
        }
        if tyres.len() < 4 {
            bail!("car has {} tyres; expected 4 (bikes not supported yet)", tyres.len());
        }

        // Rims belong to the nearest tyre.
        // The game's cars face -Z (like a right-handed camera): front wheels have z < 0.
        let mut wheels: Vec<WheelVisual> = tyres.iter().map(|&(i, c, _)| WheelVisual { parts: vec![i], centre: c, front: c.z < 0.0 }).collect();
        for (i, inst) in scene.instances.iter().enumerate() {
            if is_rim(&inst.name) {
                let (lo, hi) = bounds(i);
                let c = (lo + hi) * 0.5;
                if let Some(w) = wheels.iter_mut().min_by(|a, b| a.centre.distance(c).total_cmp(&b.centre.distance(c))) {
                    w.parts.push(i);
                }
            }
        }

        // Chassis: a box over the body from just above the axles to the roof; mass ~1400 kg (tune later, V-02).
        let axle_y = tyres.iter().map(|t| t.1.y).sum::<f32>() / tyres.len() as f32;
        let lo = Vec3::new(body_lo.x, axle_y, body_lo.z);
        let half = (body_hi - lo) * 0.5;
        let centre = (body_hi + lo) * 0.5;
        let rotation = Quat::from_rotation_y(heading);
        let body = RigidBodyBuilder::dynamic()
            .pose(Pose::from_parts(position, rotation))
            .linear_damping(0.05)
            .angular_damping(0.5)
            .can_sleep(false)
            .ccd_enabled(true);
        let chassis = world.physics.insert_body(body);
        let collider = ColliderBuilder::cuboid(half.x, half.y, half.z).translation(centre).mass(1400.0).friction(0.3);
        world.physics.insert_collider(collider, Some(chassis));

        let mut controller = DynamicRayCastVehicleController::new(chassis);
        controller.index_up_axis = 1;
        controller.index_forward_axis = 2; // the car faces -Z: forward forces are negated below
        let suspension_rest = 0.25;
        let tuning = WheelTuning {
            suspension_stiffness: 30.0,
            suspension_compression: 2.4,
            suspension_damping: 3.0,
            max_suspension_travel: 0.3,
            side_friction_stiffness: 1.0,
            friction_slip: 2.2,
            max_suspension_force: 40000.0,
        };
        for &(_, c, radius) in &tyres {
            // Suspension anchor above the wheel centre so the rest position matches the model.
            let anchor = c + Vec3::Y * suspension_rest;
            controller.add_wheel(anchor, -Vec3::Y, -Vec3::X, suspension_rest, radius, &tuning);
        }

        Ok(Car {
            chassis,
            controller,
            wheels,
            rest: scene.instances.iter().map(|i| i.transform).collect(),
            spawn: (position, rotation),
            steer_angle: 0.0,
        })
    }

    /// Applies controls and advances the vehicle by one physics step (call before `PhysicsWorld::step`).
    pub fn update(&mut self, world: &mut World, controls: Controls, dt: f32) {
        if controls.reset {
            self.reset(world);
        }
        let speed = self.speed(world);
        // Speed-sensitive steering with a rate limit, like most arcade racers.
        let max_steer = 0.55 / (1.0 + speed.abs() * 0.035);
        let target = controls.steer * max_steer;
        self.steer_angle += (target - self.steer_angle).clamp(-3.0 * dt, 3.0 * dt);

        // Throttle forward; brake pedal brakes when moving forward, reverses when (nearly) stopped.
        let forward_speed = speed;
        let (engine, brake) = if controls.brake > 0.05 && forward_speed < 1.0 {
            (-controls.brake * 2500.0, 0.0)
        } else {
            (controls.throttle * 5500.0, controls.brake * 60.0)
        };
        for (i, wheel) in self.controller.wheels_mut().iter_mut().enumerate() {
            let front = self.wheels[i].front;
            wheel.steering = if front { self.steer_angle } else { 0.0 };
            wheel.engine_force = if front { 0.0 } else { -engine }; // rear-wheel drive; -Z is forward
            wheel.brake = brake + if controls.handbrake && !front { 120.0 } else { 0.0 };
            wheel.side_friction_stiffness = if controls.handbrake && !front { 0.35 } else { 1.0 };
        }
        let chassis = self.chassis;
        let PhysicsWorld { broad_phase, narrow_phase, bodies, colliders, .. } = &mut world.physics;
        let queries = broad_phase.as_query_pipeline_mut(
            narrow_phase.query_dispatcher(),
            bodies,
            colliders,
            QueryFilter::exclude_dynamic().exclude_rigid_body(chassis),
        );
        self.controller.update_vehicle(dt, queries);
    }

    pub fn reset(&mut self, world: &mut World) {
        let body = &mut world.physics.bodies[self.chassis];
        let (p, r) = self.spawn;
        // Respawn where the car is now (upright, a little above), or at the spawn point if it fell out.
        let here = body.translation();
        let pos = if here.y > -50.0 { here + Vec3::Y * 1.5 } else { p };
        let yaw = self.heading(world);
        let body = &mut world.physics.bodies[self.chassis];
        body.set_position(Pose::from_parts(pos, if here.y > -50.0 { Quat::from_rotation_y(yaw) } else { r }), true);
        body.set_linvel(Vec3::ZERO, true);
        body.set_angvel(Vec3::ZERO, true);
    }

    /// Forward speed in m/s (negative when reversing).
    pub fn speed(&self, world: &World) -> f32 {
        let body = &world.physics.bodies[self.chassis];
        body.linvel().dot(body.rotation() * -Vec3::Z)
    }

    /// Sideways speed in m/s (positive = sliding to the car's right); drives the skid sound.
    pub fn lateral_speed(&self, world: &World) -> f32 {
        let body = &world.physics.bodies[self.chassis];
        body.linvel().dot(body.rotation() * Vec3::X)
    }

    pub fn heading(&self, world: &World) -> f32 {
        let f = world.physics.bodies[self.chassis].rotation() * -Vec3::Z;
        f.x.atan2(f.z)
    }

    pub fn pose(&self, world: &World) -> Mat4 {
        let body = &world.physics.bodies[self.chassis];
        Mat4::from_rotation_translation(*body.rotation(), body.translation())
    }

    /// World transforms for every instance of the car scene: body parts follow the chassis; wheels also follow
    /// their suspension, steering and spin.
    pub fn instance_transforms(&self, world: &World) -> Vec<Mat4> {
        let chassis = self.pose(world);
        let mut out: Vec<Mat4> = self.rest.iter().map(|t| chassis * *t).collect();
        for (i, wheel) in self.controller.wheels().iter().enumerate() {
            let visual = &self.wheels[i];
            let rest_len = wheel.suspension_rest_length;
            let drop = (wheel.raycast_info().suspension_length - rest_len).clamp(-0.3, 0.3);
            let local = Mat4::from_translation(visual.centre - Vec3::Y * drop)
                * Mat4::from_rotation_y(if visual.front { self.steer_angle } else { 0.0 })
                * Mat4::from_rotation_x(wheel.rotation)
                * Mat4::from_translation(-visual.centre);
            for &part in &visual.parts {
                out[part] = chassis * local * self.rest[part];
            }
        }
        out
    }
}

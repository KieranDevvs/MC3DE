//! The AI driver controller (AI-03; vtable 0x631590, constructor FUN_00416D38, reset FUN_00416DC8, update
//! FUN_00417300 → FUN_00417C10): turns a goal (a point, the direction to pass it in and a target speed, written by
//! the opponent racer FUN_004032A8) into the car's steer / throttle / brake / handbrake (car +0x6C..+0x78) and the
//! gear choice (FUN_0025F998). The racer side (goal choice, FUN_00403450) and its target speed (FUN_00404778,
//! FUN_00418870) are here too.
//!
//! The slipstream turbo use (+0x119) and the nitro use (+0x11A, from a race's kind-16 triggers) are in the
//! opponent's step (main.rs).

use glam::Vec3;

/// The car-sim tune's AI block (+0x90, tag 0x7A2540), fields by offset.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct AiTune {
    /// +0x04: the corner speed coefficient (FUN_00404700; ≤ 0 → 0.5).
    #[serde(rename = "A04")]
    pub a04: f32,
    #[serde(rename = "A08")]
    pub a08: f32,
    /// +0x0C: the steering scale while handbrake-sliding (FUN_00417C10).
    #[serde(rename = "A0C")]
    pub a0c: f32,
    /// +0x10: FUN_00404648's deceleration (≤ 0 → 0.5).
    #[serde(rename = "A10")]
    pub a10: f32,
    /// +0x14: the steering gain on the heading error (FUN_00417B28).
    #[serde(rename = "A14")]
    pub a14: f32,
    /// +0x18: the steering exponent above 13.4112 m/s (FUN_00417B28, FUN_0041CF50 pow).
    #[serde(rename = "A18")]
    pub a18: f32,
    #[serde(rename = "A1C")]
    pub a1c: f32,
    #[serde(rename = "A20")]
    pub a20: f32,
    #[serde(rename = "A24")]
    pub a24: f32,
    /// +0x28: the bike controller's steering threshold (FUN_00417300).
    #[serde(rename = "A28")]
    pub a28: f32,
}

impl AiTune {
    /// FUN_00402700's tail: an opponent's `CarAiInfo` values (`mc3_assets::race::AI_INFO`) that are not negative
    /// replace the car's.
    pub fn apply_info(&mut self, info: &[f32; 8]) {
        let slots = [&mut self.a04, &mut self.a08, &mut self.a0c, &mut self.a10, &mut self.a14, &mut self.a1c, &mut self.a20, &mut self.a24];
        for (slot, &v) in slots.into_iter().zip(info) {
            if 0.0 <= v {
                *slot = v;
            }
        }
    }
}

/// The driver globals (DAT_00618C04..C50; only read, never written).
const SLIDE_DECAY: f32 = 2.0; // DAT_00618C08
const SLIDE_RISE: f32 = 10.0; // DAT_00618C04
const SLIDE_IMPULSE: f32 = 1300.0; // DAT_00618C10
const TURN_BASE: f32 = 3.0; // DAT_00618C14
const TURN_PER_SPEED: f32 = 0.1; // DAT_00618C18
const TURN_SCALE_REVERSE: f32 = 1.1; // DAT_00618C1C
const COAST_DIST: f32 = 2.0; // DAT_00618C20
const BRAKE_DIST: f32 = 20.0; // DAT_00618C24
const STEER_MAX: f32 = 1.0; // DAT_00618C28
const STEER_RATE_IN: f32 = 4.0; // DAT_00618C30
const STEER_RATE_OUT: f32 = 6.0; // DAT_00618C34
const BRAKE_RATE_UP: f32 = 2.0; // DAT_00618C38
const BRAKE_RATE_DOWN: f32 = 30.0; // DAT_00618C3C
const HANDBRAKE_RATE: f32 = 10.0; // DAT_00618C40
const THROTTLE_RATE: f32 = 35.0; // DAT_00618C44

/// The goal record (controller +0x38, 0x3C bytes, copied by FUN_0040FAF8).
#[derive(Clone, Copy, Debug, Default)]
pub struct Goal {
    /// +0x00: the point.
    pub pos: Vec3,
    /// +0x0C: the direction to pass it in (the curve's end tangent, FUN_00418870).
    pub dir: Vec3,
    /// +0x28: the navigator made this goal (FUN_003FB968 sets it; a direct goal or none leaves the reset's 0): the
    /// driver then levels the vehicle in the air.
    pub routed: bool,
    /// +0x29: blocked (FUN_00403938): no throttle, half brake.
    pub blocked: bool,
    /// +0x2C..+0x34 and +0x38: the road's direction ahead and its length; the handbrake turn needs the car more
    /// than ~24° off it with more than 10 m of it left.
    pub road_dir: Vec3,
    pub road_len: f32,
}

/// What the controller reads of the car (vehicle +0x68 → +0x10 matrix, +0xB0 speed, whl2 +0xF8).
#[derive(Clone, Copy, Debug)]
pub struct CarView {
    pub pos: Vec3,
    pub x_row: Vec3,
    pub z_row: Vec3,
    /// The matrix position's change per second.
    pub velocity: Vec3,
    /// car +0xB0.
    pub speed: f32,
    /// The rear wheel's longitudinal position (car +0xDC → +0xF8).
    pub rear_wheel_z: f32,
    /// Car vt+0x38 (+0x154): the time in the air.
    pub airtime: f32,
    /// FUN_002C31D8: two wheels.
    pub bike: bool,
}

/// The controller's outputs for the car.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Output {
    /// car +0x6C, the game's sign (+ = right).
    pub steer: f32,
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: f32,
    /// FUN_0025F998(car, state − 1) on a state change: −1 reverse (FUN_00267468), 1 forward (FUN_002674A8).
    pub gear: i8,
    /// The forced modes' FUN_002674F0(gearbox, n) (0 reverse, 1 neutral, 2 first) with the gearbox +0x1C zeroed.
    pub force_gear: Option<i32>,
    /// The arcade sticks +0x24 (X) / +0x20 (Y) and the stunt button (+0x28 bit 0).
    pub stick_x: f32,
    pub stick_y: f32,
    pub stunt: bool,
    /// The slide is over 0.5: the aero scale (car +8 → +4) becomes DAT_00618C0C (0x4186D4).
    pub sliding: bool,
}

/// DAT_00618C0C: the aero scale of a car in a slide.
pub const SLIDE_AERO: f32 = 0.7;

#[derive(Clone, Debug)]
pub struct Driver {
    /// +0x0C throttle, +0x10 brake, +0x14 handbrake, +0x18 steer.
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub steer: f32,
    /// +0x2C: 0 reversing, 1 stopped, 2 driving.
    pub state: i16,
    /// +0x74: the target speed (FUN_004171E0).
    pub target_speed: f32,
    pub goal: Goal,
    /// +0x108 / +0x10C timers, +0x110 slide, +0x114 throttle cap, +0x118 steering exponent on, +0x144 the turning
    /// circle scale.
    t108: f32,
    t10c: f32,
    slide: f32,
    cap: f32,
    pow: bool,
    circle_scale: f32,
    /// +0x24 / +0x20 / +0x28 bit 0, kept between frames.
    stick_x: f32,
    stick_y: f32,
    stunt: bool,
    /// +0x11F / +0x120 (path +0x15F / +0x15E, FUN_003FDA50): this rider wheelies / tucks.
    pub wheelies: bool,
    pub tucks: bool,
    /// +0x13C / +0x140: a full handbrake stop with this steer, for the next FUN_00417C10 (FUN_003FB2B8).
    skid: Option<f32>,
}

impl Default for Driver {
    fn default() -> Self {
        Driver::new()
    }
}

impl Driver {
    /// FUN_00416DC8.
    pub fn new() -> Driver {
        Driver {
            throttle: 0.0,
            brake: 0.0,
            handbrake: 1.0,
            steer: 0.0,
            state: 1,
            target_speed: 0.0,
            goal: Goal::default(),
            t108: 0.0,
            t10c: 1.666,
            slide: 0.0,
            cap: 1.0,
            pow: true,
            circle_scale: 1.0,
            stick_x: 0.0,
            stick_y: 0.0,
            stunt: false,
            wheelies: false,
            tucks: false,
            skid: None,
        }
    }

    /// FUN_003FB2B8 (a finished racer, after every path frame): the next FUN_00417C10 ends with brake and handbrake 1
    /// and this steer.
    pub fn skid(&mut self, steer: f32) {
        self.skid = Some(steer);
    }

    /// The reset FUN_00416DC8 alone (driver vt+0x0C, run by the owner reset FUN_0059AE78): the fields of its table;
    /// the target speed and goal are kept.
    pub fn reset(&mut self) {
        *self = Driver { target_speed: self.target_speed, goal: self.goal, ..Driver::new() };
    }

    /// FUN_004032A8: the throttle cap +0x114 = the path's +0x28 when ≥ 0.
    pub fn set_cap(&mut self, cap: f32) {
        if 0.0 <= cap {
            self.cap = cap;
        }
    }

    /// FUN_00418C90: whether the goal lies outside the car's turning circles (radius (3 + 0.1·speed) · scale, about
    /// the rear axle); false sends the car into reverse.
    fn reachable(&self, car: &CarView, goal: Vec3) -> bool {
        let w = car.rear_wheel_z;
        let r = (TURN_BASE + TURN_PER_SPEED * car.speed) * self.circle_scale;
        let r2 = r * r;
        let off = (r2 - w * w).max(0.0).sqrt();
        let px = (goal.x - car.pos.x) - car.z_row.x * w;
        let pz = (goal.z - car.pos.z) - car.z_row.z * w;
        if px * car.z_row.x + pz * car.z_row.z < 0.0 {
            let (ax, az) = (px - car.x_row.x * off, pz - car.x_row.z * off);
            let (bx, bz) = (px + car.x_row.x * off, pz + car.x_row.z * off);
            r2 < ax * ax + az * az && r2 < bx * bx + bz * bz
        } else {
            (r + off) * (r + off) < px * px + pz * pz
        }
    }

    /// FUN_00417300's forced modes (the pre-race hold, `prerace.rs`): launch (+0x11C) and stop (+0x11E) write the car
    /// inputs directly and skip FUN_00417C10 and the slide decay; None runs [`Driver::update`].
    pub fn forced(&mut self, mode: crate::prerace::Mode) -> Option<Output> {
        match mode {
            // The pre-race launch's steer +0x128 is path +0x138, 0 from the path reset.
            crate::prerace::Mode::Launch => Some(self.launch(0.0)),
            crate::prerace::Mode::Stop(t) => {
                self.throttle = t;
                self.state = 1;
                Some(Output { throttle: t, brake: 1.0, force_gear: Some(1), ..self.sticks() })
            }
            crate::prerace::Mode::Drive => None,
        }
    }

    /// FUN_00417300's launch (+0x11C, from path +0x134): throttle 1, handbrake 1, brake 0, the steer +0x18 = car +0x6C =
    /// +0x128 (path +0x138, unclamped here), state 2 and first gear (FUN_002674F0(gearbox, 2), the gearbox +0x1C
    /// zeroed); FUN_00417C10 and the slide decay are skipped.
    pub fn launch(&mut self, steer: f32) -> Output {
        self.steer = steer;
        self.state = 2;
        Output { steer, throttle: 1.0, handbrake: 1.0, force_gear: Some(2), ..self.sticks() }
    }

    /// An output holding only the stored sticks and stunt button.
    fn sticks(&self) -> Output {
        Output { stick_x: self.stick_x, stick_y: self.stick_y, stunt: self.stunt, ..Default::default() }
    }

    /// The driver's contact handler vt+0x14 FUN_00416EB8, called by the owner's contact callback FUN_002C5308 for each
    /// contact: only a contact with the player's car counts (the other archetype's type flag 8, set only by the
    /// player-car set-up at 0x50C06C; the AI's sets 4 at 0x416798). Above 25 m/s, with the player more than 1 m ahead
    /// along the racer's z row (x / z) and the summed contact impulse's part along the racer's x row (x / z) above
    /// DAT_00618C10 = 1300 (and above 3000, unless the slide is already above 0.05), the slide rises toward 1 at
    /// (clamp((speed − 40.2336) / 40.2336, 0, 1) + 1) · DAT_00618C04 = 10 per second. A two-wheeler needs no player
    /// ahead and its slide rises five times as fast; true once it is above 0.5: the rider is thrown.
    pub fn collide(&mut self, car: &CarView, other_pos: Vec3, impulse: Vec3, dt: f32) -> bool {
        if car.speed <= 25.0 {
            return false;
        }
        let ahead = (other_pos.x - car.pos.x) * car.z_row.x + (other_pos.z - car.pos.z) * car.z_row.z;
        let side = (impulse.x * car.x_row.x + impulse.z * car.x_row.z).abs();
        if !(3000.0 < side || 0.05 < self.slide) || (!car.bike && ahead <= 1.0) || side <= SLIDE_IMPULSE {
            return false;
        }
        let f = ((car.speed - 40.2336) / 40.2336).clamp(0.0, 1.0);
        let rate = (f + 1.0) * SLIDE_RISE * if car.bike { 5.0 } else { 1.0 };
        self.slide = (self.slide + rate * dt).min(1.0);
        car.bike && 0.5 < self.slide
    }

    /// The slide value +0x110.
    #[cfg(test)]
    pub fn slide(&self) -> f32 {
        self.slide
    }

    /// FUN_00417300 with FUN_00417C10, once a frame.
    pub fn update(&mut self, car: &CarView, tune: &AiTune, dt: f32) -> Output {
        let old_state = self.state;
        self.steer_and_pedals(car, tune, dt);
        let gear = if self.state != old_state { (self.state - 1).signum() as i8 } else { 0 };
        let mut out = Output {
            steer: self.steer,
            throttle: self.throttle.min(self.cap),
            brake: self.brake,
            handbrake: self.handbrake,
            gear,
            sliding: 0.5 < self.slide,
            ..Default::default()
        };
        if self.goal.blocked {
            out.throttle = 0.0;
            out.brake = 0.5;
        }
        self.sticks_and_stunts(car, tune);
        (out.stick_x, out.stick_y, out.stunt) = (self.stick_x, self.stick_y, self.stunt);
        // The slide value decays at DAT_00618C08 per second.
        if self.slide < 0.0 {
            self.slide = (self.slide + SLIDE_DECAY * dt).min(0.0);
        } else if 0.0 < self.slide {
            self.slide = (self.slide - SLIDE_DECAY * dt).max(0.0);
        }
        out
    }

    /// FUN_00417300's arcade outputs, after the car's inputs are written (0x4177C0..0x417AAC). In the air on a
    /// navigator goal the stunt button is held, stick X follows the steering and stick Y the nose, so the air control
    /// levels the vehicle. Otherwise a car leaves stick Y at 1 with the button up; a two-wheeler drops the handbrake,
    /// leans hard past the tune's +0x28, or running straight at full throttle wheelies (10 to 50 m/s) or tucks (above
    /// 50 m/s), and above 25 m/s its stored throttle and brake are held under 1 − |steer| and its square, which act
    /// from the next frame.
    fn sticks_and_stunts(&mut self, car: &CarView, tune: &AiTune) {
        // +0x121 (path +0x15D's lean request) is never set.
        self.stick_x = 0.0;
        self.stunt = false;
        if 0.01 < car.airtime && self.goal.routed {
            self.stunt = true;
            self.stick_x = (self.steer * 2.5).clamp(-1.0, 1.0);
            self.stick_y = (car.z_row.y * 12.0).clamp(-1.0, 1.0);
            return;
        }
        if !car.bike {
            self.stick_y = 1.0;
            return;
        }
        self.handbrake = 0.0;
        if tune.a28 < self.steer.abs() {
            self.stick_x = self.steer.clamp(-1.0, 1.0);
            self.stunt = true;
        } else {
            self.stick_y = 0.0;
            if self.wheelies && self.steer.abs() < 0.075 && 1.0 <= self.throttle && 10.0 < car.speed && car.speed < 50.0 {
                self.stunt = true;
                self.stick_y = -((-0.78525 - asin(car.z_row.y.clamp(-1.0, 1.0))) * 2.0).clamp(-1.0, 1.0);
            } else if self.tucks && self.steer < 0.075 && 1.0 <= self.throttle && 50.0 < car.speed {
                self.stunt = true;
                self.stick_y = -1.0;
            }
        }
        if 25.0 < car.speed {
            let k = 1.0 - self.steer.abs();
            self.throttle = self.throttle.min(k).max(0.0);
            self.brake = self.brake.min(k * k).max(0.0);
        }
    }

    /// FUN_00417C10.
    fn steer_and_pedals(&mut self, car: &CarView, tune: &AiTune, dt: f32) {
        let speed = car.velocity.length();
        let vz = car.velocity.dot(car.z_row);
        let to_goal = self.goal.pos - car.pos;
        let dist = to_goal.length();
        let (gx, gz) = if 1e-6 < dist { (to_goal.x / dist, to_goal.z / dist) } else { (to_goal.x, to_goal.z) };
        let (mut target_steer, mut brake, mut throttle, mut handbrake) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut state = self.state;
        if dist < 1.0 {
            brake = 1.0;
            if speed < 8.9408 {
                state = 1;
            }
        } else if !self.reachable(car, self.goal.pos) || self.t10c <= 0.666 {
            // Reverse out: steer the other way while backing up.
            self.circle_scale = TURN_SCALE_REVERSE;
            if vz <= -0.44704 {
                // Still rolling forward: brake first.
                let c = -(gz * car.z_row.x - gx * car.z_row.z);
                target_steer = steer_curve(speed, asin(c.clamp(-1.0, 1.0)), STEER_MAX, tune, self.pow);
                if 1 < state {
                    self.t108 = 0.0;
                    state = 1;
                }
                brake = 1.0;
            } else {
                let c = gz * car.z_row.x - gx * car.z_row.z;
                target_steer = steer_curve(speed, asin(c.clamp(-1.0, 1.0)), STEER_MAX, tune, self.pow);
                if state < 1 {
                    self.t10c += dt;
                    self.t108 += dt;
                } else {
                    state = 0;
                    self.t108 = 0.0;
                    self.t10c = 0.0;
                }
                if 0.0 < self.t108 {
                    throttle = 0.5;
                }
            }
        } else {
            self.circle_scale = 1.0;
            if state < 2 {
                state = 2;
                self.t108 = 0.0;
            } else {
                self.t108 += dt;
            }
            if vz <= 0.89408 {
                let (tangent, _) = curve(car.pos, self.goal.pos, self.goal.dir);
                let c = -(tangent.z * car.z_row.x - tangent.x * car.z_row.z);
                target_steer = steer_curve(speed, asin(c.clamp(-1.0, 1.0)), STEER_MAX, tune, self.pow);
                let v = self.target_speed;
                let stop2 = v * v + BRAKE_DIST * 0.89408 * dist;
                let go2 = v * v + COAST_DIST * 0.89408 * dist;
                if stop2 < speed * speed {
                    let b = if 0.0 < stop2 { (speed - stop2.sqrt()) * 0.2 } else { 1.0 };
                    brake = b.clamp(0.0, 1.0);
                } else if speed * speed < go2 && 0.0 < self.t108 {
                    let t = if go2 <= 0.0 || 24.5872 < v { 1.0 } else { (go2.sqrt() - speed) * 0.666 };
                    throttle = t.clamp(0.0, 1.0);
                }
                // The handbrake turn: fast, well off the road ahead, steering against the turn still to make.
                let road = self.goal.road_dir;
                let cross = road.x * car.z_row.z - road.z * car.z_row.x;
                if !car.bike
                    && 31.292799 < speed
                    && 10.0 < self.goal.road_len
                    && car.z_row.dot(road).abs() < 0.91
                    && (target_steer < 0.0) != (-cross < 0.0)
                    && 0.1 < target_steer.abs()
                {
                    target_steer = (target_steer * tune.a0c).clamp(-1.0, 1.0);
                    handbrake = 1.0;
                    brake = 0.0;
                }
            } else {
                brake = 1.0;
            }
        }
        // Steering: rate-limited at speed (DAT_00618C30 toward zero, DAT_00618C34 away), direct below 27 m/s.
        if 27.0 <= speed {
            let s = self.steer;
            let rate = if s * (s - target_steer) < 0.0 { STEER_RATE_IN } else { STEER_RATE_OUT };
            self.steer = approach(s, target_steer, rate * dt);
        } else {
            self.steer = target_steer;
        }
        if 0.1 < self.slide {
            self.steer = approach(self.steer, 0.0, 5.0 * dt);
        }
        let brake_rate = if self.brake < brake { BRAKE_RATE_UP } else { BRAKE_RATE_DOWN };
        self.brake = approach(self.brake, brake, brake_rate * dt);
        self.handbrake = approach(self.handbrake, handbrake, HANDBRAKE_RATE * dt);
        self.throttle = approach(self.throttle, throttle, THROTTLE_RATE * dt);
        self.state = state;
        if let Some(steer) = self.skid.take() {
            self.brake = 1.0;
            self.steer = steer;
            self.handbrake = 1.0;
        }
    }
}

/// FUN_003FB2B8's steer for a finished racer's handbrake stop: full lock away from the nearest player within 30 m
/// (FUN_003FB0A8), else the nearest other racer within 15 m (FUN_003FAE50), both more than −15 m along the car's forward
/// (−z row); −1 when it is to the right. With neither, the sign of the current steer (0 for none).
pub fn finish_steer(pos: Vec3, z_row: Vec3, steer: f32, players: &[Vec3], racers: &[Vec3]) -> f32 {
    let l2 = z_row.length_squared();
    let f = if 1e-5 < l2 { -z_row / l2.sqrt() } else { Vec3::X };
    let nearest = |list: &[Vec3], limit: f32| {
        list.iter().map(|p| *p - pos).filter(|d| -15.0 < d.dot(f)).fold((limit, None), |b, d| if d.length_squared() < b.0 { (d.length_squared(), Some(d)) } else { b }).1
    };
    match nearest(players, 900.0).or_else(|| nearest(racers, 225.0)) {
        Some(d) if 0.0 < z_row.z * d.x - z_row.x * d.z => -1.0,
        Some(_) => 1.0,
        None if 0.0 < steer => 1.0,
        None if steer < 0.0 => -1.0,
        None => 0.0,
    }
}

/// FUN_003FBC90: at the end of the route the goal moves sideways clear of the cars parked round the last waypoint.
/// `cars`: every player's and other racer's position; those within min(`radius`, `half_width`) + 6 m (x / z) of the
/// waypoint `last` count. Each one ahead of the car has a sideways offset from its line to the goal; the goal takes the
/// nearer of the first free places to the left and to the right, 3.02 m from each car in the way (one behind the car
/// counts at −100).
pub fn park_goal(pos: Vec3, goal: Vec3, last: (f32, f32), radius: f32, half_width: f32, cars: &[Vec3]) -> Vec3 {
    let r = radius.min(half_width) + 6.0;
    let to = goal - pos;
    let u = if 1e-5 < to.length_squared() { to.normalize() } else { Vec3::X };
    let side = Vec3::new(-u.z, 0.0, u.x);
    let offsets: Vec<f32> = cars
        .iter()
        .filter(|c| (c.x - last.0).powi(2) + (c.z - last.1).powi(2) < r * r)
        .map(|c| {
            let d = *c - pos;
            if d.x * u.x + d.z * u.z < 0.0 { -100.0 } else { d.dot(side) }
        })
        .collect();
    let free = |step: f32| {
        let mut at = 0.0f32;
        while let Some(o) = offsets.iter().find(|&&o| o - 3.0 < at && at < o + 3.0) {
            at = o + step;
        }
        at
    };
    let (low, high) = (free(-3.02), free(3.02));
    let shift = if low.abs() < high.abs() { low } else { high };
    goal + side * shift
}

/// The racer path's rubber band (path +0x24 throttle limit, +0x7C..+0x94; set from the `.rac` record by FUN_00402700,
/// each value falling back to DAT_00662828.. when the record's is negative).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RubberBand {
    /// +0x24 (`ThrottleLimit`, FUN_003FA2D8).
    pub throttle_limit: f32,
    /// +0x7C (default 223.69 m/s, i.e. off).
    pub min_speed: f32,
    /// +0x80 / +0x84 / +0x88 (defaults 10000, 11000, 0.7).
    pub min_dist: f32,
    pub max_dist: f32,
    pub min_throttle: f32,
    /// +0x8C / +0x90 / +0x94 (defaults 10000, 11000, 1).
    pub behind_min_dist: f32,
    pub behind_max_dist: f32,
    pub behind_max_throttle: f32,
    /// +0x98 `OutsideTrafficThresholdSpeed` (default 1) and +0x9C `OutsideTrafficPenalty` (1 from the path's set-up
    /// at 0x3FA274, kept when the record's is negative).
    pub outside_speed: f32,
    pub outside_penalty: f32,
}

impl RubberBand {
    pub fn from_record(throttle_limit: f32, r: &mc3_assets::race::RubberBand) -> RubberBand {
        let or = |v: f32, d: f32| if 0.0 <= v { v } else { d };
        RubberBand {
            throttle_limit,
            min_speed: or(r.min_speed, 223.69),
            min_dist: or(r.min_dist, 10000.0),
            max_dist: or(r.max_dist, 11000.0),
            min_throttle: or(r.min_throttle, 0.7),
            behind_min_dist: or(r.behind_min_dist, 10000.0),
            behind_max_dist: or(r.behind_max_dist, 11000.0),
            behind_max_throttle: or(r.behind_max_throttle, 1.0),
            outside_speed: or(r.outside_traffic_speed, 1.0),
            outside_penalty: or(r.outside_traffic_penalty, 1.0),
        }
    }

    /// FUN_003F6018's rewrite from a difficulty preset (`difficulty::race_preset`): `ThrottleLimit` as it is
    /// (FUN_003FA2D8), every other value falling back to its default (DAT_00662828..) when negative.
    pub fn from_preset(p: &mc3_assets::rubberbanding::Preset) -> RubberBand {
        let or = |v: f32, d: f32| if v < 0.0 { d } else { v };
        RubberBand {
            throttle_limit: p.throttle_limit,
            min_speed: or(p.min_speed, 223.69),
            min_dist: or(p.min_dist, 10000.0),
            max_dist: or(p.max_dist, 11000.0),
            min_throttle: or(p.min_throttle, 0.7),
            behind_min_dist: or(p.behind_min_dist, 10000.0),
            behind_max_dist: or(p.behind_max_dist, 11000.0),
            behind_max_throttle: or(p.behind_max_throttle, 1.0),
            outside_speed: or(p.outside_traffic_speed, 1.0),
            outside_penalty: or(p.outside_traffic_penalty, 1.0),
        }
    }

    /// FUN_003FB4B0, the outside-traffic penalty on the cap (+0x28 ·= +0x9C): when the racer's lead d (path +0x1C,
    /// without the place offsets) is above −(view 0's circle 2 radius, the traffic bubble), its car's speed (car +0xB0)
    /// is at least 0.44704 · the transmission's `High` (mph) · +0x98, and its (x, z) is inside no local player's
    /// circle 2 (region vt+0x1C 0x501260: distance² ≤ r²). Otherwise 1.
    pub fn outside_traffic(&self, lead: f32, speed: f32, high_mph: f32, bubble_radius: f32, inside: bool) -> f32 {
        if -bubble_radius < lead && 0.44704 * high_mph * self.outside_speed <= speed && !inside { self.outside_penalty } else { 1.0 }
    }

    /// FUN_003FA988's throttle cap (path +0x28) from the racer's speed (+0xE8) and its lead d (path +0x20, from
    /// FUN_003DC158: the nearest unfinished player's distance remaining minus the racer's; > 0 = the racer leads).
    /// At or below the minimum speed the cap is 1. Leading: min(T, T + (MinThrottle − T)·u), u = clamp((d − MinDist) /
    /// (MaxDist − MinDist)); trailing: min(1, T + (BehindMaxThrottle − T)·u), u = clamp((−BehindMinDist − d) /
    /// (BehindMaxDist − BehindMinDist)).
    pub fn cap(&self, speed: f32, lead: f32) -> f32 {
        let t = self.throttle_limit;
        if speed <= self.min_speed {
            return 1.0;
        }
        if 0.0 < lead {
            let u = ((lead - self.min_dist) / (self.max_dist - self.min_dist)).clamp(0.0, 1.0);
            t.min(t + (self.min_throttle - t) * u)
        } else {
            let u = ((-self.behind_min_dist - lead) / (self.behind_max_dist - self.behind_min_dist)).clamp(0.0, 1.0);
            (t + (self.behind_max_throttle - t) * u).min(1.0)
        }
    }
}

fn approach(v: f32, target: f32, step: f32) -> f32 {
    if v < target {
        (v + step).min(target)
    } else if target < v {
        (v - step).max(target)
    } else {
        v
    }
}

/// FUN_0041CAD0: asin through atan2.
fn asin(x: f32) -> f32 {
    x.asin()
}

/// FUN_00417B28: the steering for a heading error θ: min(gain·|θ|, max), raised to the tune's exponent above
/// 13.4112 m/s, signed, then scaled by 0.7 → 1.5 over 20 → 85 m/s (FUN_005B2580).
pub fn steer_curve(speed: f32, theta: f32, max: f32, tune: &AiTune, pow: bool) -> f32 {
    let mut s = (tune.a14 * theta.abs()).min(max).max(0.0);
    if pow && 13.4112 < speed {
        s = if tune.a18 == 0.0 { 1.0 } else if s == 0.0 { 0.0 } else { s.powf(tune.a18) };
    }
    s *= if 0.0 < theta { 1.0 } else if theta < 0.0 { -1.0 } else { 0.0 };
    let u = ((speed - 20.0) / (85.0 - 20.0)).clamp(0.0, 1.0);
    s * (0.7 + (1.5 - 0.7) * u)
}

/// FUN_00418870: the cubic from `from` to `to` arriving along `dir` (its end tangent scaled by
/// (k·e·e^−k + 0.25) · 1.25 · L with k = 0.02 L): returns the start direction (unit) and the 12 points (from + P(i/11)
/// + (0, 0.5, 0)).
pub fn curve(from: Vec3, to: Vec3, dir: Vec3) -> (Vec3, [Vec3; 12]) {
    let mut n = to - from;
    let len = n.length();
    let mut t = Vec3::ZERO;
    if 1.0 < len {
        n /= len;
        let k = len * 0.02;
        t = dir * ((k * std::f32::consts::E * (-k).exp() + 0.25) * 1.25 * len);
    }
    let a = n * (-2.0 * len) + t;
    let b = n * (3.0 * len) - t;
    let mut tangent = (a * 0.01 + b) * 0.0001;
    let l2 = tangent.length_squared();
    if 1e-12 < l2 {
        tangent /= l2.sqrt();
    }
    let mut pts = [from + Vec3::new(0.0, 0.5, 0.0); 12];
    for (i, p) in pts.iter_mut().enumerate().skip(1) {
        let s = i as f32 / 11.0;
        *p = from + (a * s + b) * (s * s) + Vec3::new(0.0, 0.5, 0.0);
    }
    (tangent, pts)
}

/// FUN_00418870's directions (racer +0x194): the start direction, then unit(3s²·a + 2s·b) at s = i / 11.
pub fn curve_dirs(from: Vec3, to: Vec3, dir: Vec3) -> [Vec3; 12] {
    let mut n = to - from;
    let len = n.length();
    let mut t = Vec3::ZERO;
    if 1.0 < len {
        n /= len;
        let k = len * 0.02;
        t = dir * ((k * std::f32::consts::E * (-k).exp() + 0.25) * 1.25 * len);
    }
    let a = n * (-2.0 * len) + t;
    let b = n * (3.0 * len) - t;
    let mut dirs = [curve(from, to, dir).0; 12];
    for (i, d) in dirs.iter_mut().enumerate().skip(1) {
        let s = i as f32 / 11.0;
        *d = (a * (3.0 * s * s) + b * (2.0 * s)).normalize_or_zero();
    }
    dirs
}

/// FUN_00404778 with FUN_00404700: the speed for a heading change θ = acos(|car z (xz) · tangent|):
/// coefficient · √(|18 / θ| / 5.34) mph → m/s, at most 111.76 m/s.
pub fn corner_speed(z_row: Vec3, tangent: Vec3, tune: &AiTune) -> f32 {
    let h = Vec3::new(z_row.x, 0.0, z_row.z).normalize_or_zero();
    let c = (h.x * tangent.x + h.z * tangent.z).abs().clamp(-0.99999, 0.99999);
    let theta = c.acos();
    let r = (18.0 / theta).abs() / 5.34;
    let coef = if tune.a04 <= 0.0 { 0.5 } else { tune.a04 };
    let v = if 0.0 < r { coef * r.sqrt() } else { 0.0 } * 0.44704;
    v.min(111.759995)
}

/// FUN_00404648(r, d): the speed from which the racer can slow to the corner speed of radius r within d —
/// u = coefficient · √r · 0.44704 (the coefficient tune +0x04, ≤ 0 → 0.5), a = tune +0x10 (≤ 0 → 0.5), x the larger
/// root of x² + (u / (a/2))·x − d / (a/2) = 0 (FUN_0041D170), giving u + a·x. FUN_00404778 caps its speed with it
/// when the goal's +0x20 (d) is positive, r = |+0x24|.
pub fn brake_speed(radius: f32, dist: f32, tune: &AiTune) -> f32 {
    let coef = if tune.a04 <= 0.0 { 0.5 } else { tune.a04 };
    let u = coef * radius.abs().sqrt() * 0.44704;
    let a = if tune.a10 <= 0.0 { 0.5 } else { tune.a10 };
    let h = a * 0.5;
    let (b, c) = (u / h, -dist / h);
    let disc = (b * b - 4.0 * c).max(0.0);
    let x = (-b + disc.sqrt()) * 0.5;
    u + a * x
}

/// FUN_00403450 step 4: the target speed v scaled by the goal's speed scale (racer +0xD4), or the floor (+0xD8) when
/// the scale is not positive, or when the floor is below v and v · scale below the floor.
pub fn scaled_speed(v: f32, scale: f32, floor: f32) -> f32 {
    if scale <= 0.0 || (floor < v && v * scale < floor) { floor } else { v * scale }
}

/// One car FUN_00403938 checks a racer against: an active player's or another racer's matrix position, z row (the
/// car's rear direction) and velocity.
#[derive(Clone, Copy, Debug)]
pub struct Neighbour {
    pub pos: Vec3,
    pub z_row: Vec3,
    pub vel: Vec3,
}

/// FUN_00403938, the blocked test (goal +0x29): with the racer at `pos` moving at `vel` (at least 20), true when a
/// neighbour also moving at least 20 within 10 m heads within acos(0.8) of it and, in the neighbour's frame (u = its
/// forward x/z, the side axis (−u.z, u.x)), the line through the racer's offset along the unit relative velocity passes
/// within 3 of it (FUN_0023A3A8), the side component of the normal from that line has the opposite sign to the world x of
/// the relative velocity and at most its size, and the normal's forward component is not positive.
pub fn blocked(pos: Vec3, vel: Vec3, neighbours: &[Neighbour]) -> bool {
    let len = |v: Vec3| { let l2 = v.length_squared(); if 0.0 < l2 { l2.sqrt() } else { 0.0 } };
    let s = len(vel);
    if !(20.0 <= s) {
        return false;
    }
    let vh = vel / s;
    let unit2 = |x: f32, z: f32| {
        let l2 = x * x + z * z;
        if l2 < 1e-12 {
            (1.0, 0.0)
        } else {
            let r = if 0.0 < l2 { 1.0 / l2.sqrt() } else { 0.0 };
            (x * r, z * r)
        }
    };
    neighbours.iter().any(|o| {
        let ws = len(o.vel);
        if !(20.0 <= ws) || !(len(o.pos - pos) <= 10.0) || !(0.8 <= (o.vel / ws).dot(vh)) {
            return false;
        }
        let (ux, uz) = unit2(-o.z_row.x, -o.z_row.z);
        let (px, pz) = (-uz, ux);
        let (ax, az) = (pos.x - o.pos.x, pos.z - o.pos.z);
        let (bx_raw, bz_raw) = (vel.x - o.vel.x, vel.z - o.vel.z);
        let (bx, bz) = unit2(bx_raw, bz_raw);
        let p1 = Vec3::new(ax * px + az * pz, 0.0, ax * ux + az * uz);
        let p2 = Vec3::new(bx * px + bz * pz, 0.0, bx * ux + bz * uz);
        let d = p1.cross(p2).cross(p2);
        let n2 = d.length_squared();
        let d = d * if 0.0 < n2 { 1.0 / n2.sqrt() } else { 0.0 };
        let miss = -d.dot(p1);
        let (nx, nz) = (-d.x, -d.z);
        !(3.0 < miss) && (nx.to_bits() ^ bx_raw.to_bits()) >> 31 == 1 && !(1.0 < (nx / bx_raw).abs()) && !(0.0 < nz)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_racers_car_ai_info_replaces_the_given_values() {
        let mut t = tune();
        t.apply_info(&[17.0, 0.0, -1.0, 6.0, 14.0, -1.0, -1.0, -1.0]);
        assert_eq!((t.a04, t.a08, t.a0c, t.a10, t.a14, t.a1c, t.a24), (17.0, 0.0, 1.0, 6.0, 14.0, 0.7, 0.85));
    }

    fn tune() -> AiTune {
        AiTune { a04: 16.0, a0c: 1.0, a10: 15.0, a14: 15.5, a18: 1.0, a1c: 0.7, a20: 1.1, a24: 0.85, a28: 0.5, ..Default::default() }
    }

    #[test]
    fn a_finished_racer_skids_away_from_the_nearest_car() {
        // Forward is −z, so +x is to the right.
        let steer = |s: f32, p: &[Vec3], r: &[Vec3]| finish_steer(Vec3::ZERO, Vec3::Z, s, p, r);
        let (right, left) = (Vec3::new(5.0, 0.0, -5.0), Vec3::new(-5.0, 0.0, -5.0));
        assert_eq!(steer(0.0, &[], &[right]), -1.0);
        assert_eq!(steer(0.0, &[], &[left]), 1.0);
        // A player within 30 m counts before a nearer racer; past 30 m, 15 m for a racer, or 15 m behind: neither.
        assert_eq!(steer(0.0, &[left * 3.0], &[right]), 1.0);
        assert_eq!(steer(0.2, &[left * 5.0], &[right * 3.0]), 1.0);
        assert_eq!(steer(-0.2, &[Vec3::new(1.0, 0.0, 16.0)], &[]), -1.0);
        assert_eq!(steer(0.0, &[], &[]), 0.0);
        let mut d = Driver::new();
        d.handbrake = 0.0;
        d.skid(-1.0);
        let out = d.update(&view(30.0), &tune(), 1.0 / 60.0);
        assert_eq!((out.brake, out.handbrake, out.steer), (1.0, 1.0, -1.0));
        // For one step only.
        let out = d.update(&view(30.0), &tune(), 1.0 / 60.0);
        assert!(out.handbrake < 1.0);
    }

    #[test]
    fn the_last_goal_moves_clear_of_parked_cars() {
        let goal = Vec3::new(0.0, 0.0, 10.0);
        let park = |cars: &[Vec3]| park_goal(Vec3::ZERO, goal, (0.0, 12.0), 10.0, 6.0, cars);
        assert_eq!(park(&[]), goal);
        // Too far from the waypoint (12 m), or already 3 m to the side: unchanged.
        assert_eq!(park(&[Vec3::new(0.0, 0.0, 25.0)]), goal);
        assert_eq!(park(&[Vec3::new(4.0, 0.0, 12.0)]), goal);
        // Driving to +z, sideways is −x: a car 1 m to that side sends it the other way.
        let g = park(&[Vec3::new(-1.0, 0.0, 12.0)]);
        assert!((g - Vec3::new(2.02, 0.0, 10.0)).length() < 1e-4, "{g}");
        // A second car there: past it too, or past the first on the other side, whichever is nearer.
        let g = park(&[Vec3::new(-1.0, 0.0, 12.0), Vec3::new(3.0, 0.0, 12.0)]);
        assert!((g - Vec3::new(-4.02, 0.0, 10.0)).length() < 1e-4, "{g}");
    }

    #[test]
    fn a_side_hit_from_the_player_ahead_raises_the_slide() {
        let dt = 1.0 / 60.0;
        let mut d = Driver::new();
        // Too slow, the player behind, or too small a side impulse: nothing.
        d.collide(&view(20.0), Vec3::new(0.0, 0.0, 3.0), Vec3::new(4000.0, 0.0, 0.0), dt);
        d.collide(&view(30.0), Vec3::new(0.0, 0.0, -3.0), Vec3::new(4000.0, 0.0, 0.0), dt);
        d.collide(&view(30.0), Vec3::new(0.0, 0.0, 3.0), Vec3::new(2000.0, 0.0, 4000.0), dt);
        assert_eq!(d.slide(), 0.0);
        // Above 3000 sideways: (0 + 1) · 10 per second.
        d.collide(&view(30.0), Vec3::new(0.0, 0.0, 3.0), Vec3::new(-4000.0, 0.0, 0.0), dt);
        assert!((d.slide() - 10.0 * dt).abs() < 1e-6);
        // Already sliding, 1300 < side ≤ 3000 keeps it rising, twice as fast at 80.4672 m/s; capped at 1.
        d.collide(&view(80.4672), Vec3::new(0.0, 0.0, 3.0), Vec3::new(1500.0, 0.0, 0.0), dt);
        assert!((d.slide() - 30.0 * dt).abs() < 1e-5);
        for _ in 0..20 {
            d.collide(&view(80.0), Vec3::new(0.0, 0.0, 3.0), Vec3::new(1500.0, 0.0, 0.0), dt);
        }
        assert_eq!(d.slide(), 1.0);
    }

    fn view(speed: f32) -> CarView {
        // Facing −z (the z row is +z), moving forward.
        CarView { pos: Vec3::ZERO, x_row: Vec3::X, z_row: Vec3::Z, velocity: Vec3::new(0.0, 0.0, -speed), speed, rear_wheel_z: 1.3, airtime: 0.0, bike: false }
    }

    #[test]
    fn a_side_hit_throws_a_rider() {
        let bike = CarView { bike: true, ..view(30.0) };
        let mut d = Driver::new();
        // The player beside it is enough, and the slide rises at 50 per second.
        assert!(!d.collide(&bike, Vec3::new(2.0, 0.0, 0.0), Vec3::new(4000.0, 0.0, 0.0), 0.008));
        assert!((d.slide() - 0.4).abs() < 1e-5);
        assert!(d.collide(&bike, Vec3::new(2.0, 0.0, 0.0), Vec3::new(4000.0, 0.0, 0.0), 0.008));
        // A car is never thrown.
        let mut c = Driver::new();
        c.slide = 0.9;
        assert!(!c.collide(&view(30.0), Vec3::new(0.0, 0.0, 3.0), Vec3::new(4000.0, 0.0, 0.0), 0.008));
    }

    #[test]
    fn sticks_level_in_the_air_and_work_a_bike() {
        let mut d = Driver::new();
        (d.steer, d.goal.routed) = (0.2, true);
        let air = CarView { airtime: 0.1, z_row: Vec3::new(0.0, 0.05, 1.0).normalize(), ..view(30.0) };
        d.sticks_and_stunts(&air, &tune());
        assert!(d.stunt && (d.stick_x - 0.5).abs() < 1e-6 && (d.stick_y - 0.6).abs() < 0.01);
        // On the ground, or without a navigator goal, a car holds stick Y up.
        d.goal.routed = false;
        d.sticks_and_stunts(&air, &tune());
        assert_eq!((d.stunt, d.stick_x, d.stick_y), (false, 0.0, 1.0));

        let bike = |speed| CarView { bike: true, ..view(speed) };
        let mut run = |steer: f32, wheelies, tucks, speed| {
            (d.steer, d.throttle, d.brake, d.handbrake) = (steer, 1.0, 1.0, 1.0);
            (d.wheelies, d.tucks) = (wheelies, tucks);
            d.sticks_and_stunts(&bike(speed), &tune());
            (d.stunt, d.stick_x, d.stick_y, d.throttle, d.handbrake)
        };
        // A hard lean leaves stick Y as it was.
        assert_eq!(run(0.6, false, false, 20.0), (true, 0.6, 1.0, 1.0, 0.0));
        // A wheelie holds the stick back until the nose is up; not for a rider without the flag.
        assert_eq!(run(0.0, true, false, 20.0), (true, 0.0, 1.0, 1.0, 0.0));
        assert_eq!(run(0.0, false, false, 20.0), (false, 0.0, 0.0, 1.0, 0.0));
        assert_eq!(run(0.0, false, true, 60.0), (true, 0.0, -1.0, 1.0, 0.0));
        // Above 25 m/s a turn takes throttle off.
        assert_eq!(run(0.25, false, false, 30.0).3, 0.75);
    }

    #[test]
    fn blocked_needs_a_close_aligned_car_on_the_relative_line() {
        let o = |x: f32, z: f32| Neighbour { pos: Vec3::new(x, 0.0, z), z_row: Vec3::new(-1.0, 0.0, 0.0), vel: Vec3::new(20.0, 0.0, 0.0) };
        let v = Vec3::new(25.0, 0.0, 0.0);
        assert!(blocked(Vec3::ZERO, v, &[o(5.0, 1.0)]));
        // The test is the same on either side along the motion.
        assert!(blocked(Vec3::ZERO, v, &[o(-5.0, 1.0)]));
        assert!(!blocked(Vec3::ZERO, v, &[o(5.0, 4.0)]));
        assert!(!blocked(Vec3::ZERO, v, &[o(11.0, 0.5)]));
        assert!(!blocked(Vec3::ZERO, Vec3::new(19.0, 0.0, 0.0), &[o(5.0, 1.0)]));
    }

    #[test]
    fn outside_traffic_penalty_applies_only_fast_and_outside_the_bubble() {
        let p = mc3_assets::rubberbanding::Preset { outside_traffic_speed: 0.75, outside_traffic_penalty: 0.75, ..Default::default() };
        let b = RubberBand::from_preset(&p);
        // High 150 mph: the threshold is 0.44704 · 150 · 0.75 = 50.29 m/s.
        assert_eq!(b.outside_traffic(0.0, 51.0, 150.0, 350.0, false), 0.75);
        assert_eq!(b.outside_traffic(0.0, 51.0, 150.0, 350.0, true), 1.0);
        assert_eq!(b.outside_traffic(0.0, 49.0, 150.0, 350.0, false), 1.0);
        // Too far behind the player (d ≤ −350): no penalty.
        assert_eq!(b.outside_traffic(-400.0, 51.0, 150.0, 350.0, false), 1.0);
        // Without a value the path keeps 1.
        let r = RubberBand::from_record(1.0, &Default::default());
        assert_eq!(r.outside_traffic(0.0, 99.0, 150.0, 350.0, false), 1.0);
    }

    #[test]
    fn rubber_band_caps_a_leader() {
        let rec = mc3_assets::race::RubberBand {
            min_dist: 25.0,
            max_dist: 75.0,
            min_throttle: 0.6,
            min_speed: 70.0 * 0.44704,
            behind_min_dist: 10.0,
            behind_max_dist: 25.0,
            behind_max_throttle: 1.0,
            ..Default::default()
        };
        let b = RubberBand::from_record(1.0, &rec);
        assert_eq!(b.cap(10.0, 100.0), 1.0, "slow: no cap");
        assert!((b.cap(40.0, 50.0) - 0.8).abs() < 1e-5);
        assert!((b.cap(40.0, 200.0) - 0.6).abs() < 1e-5);
        assert_eq!(b.cap(40.0, -30.0), 1.0);
    }

    #[test]
    fn curve_ends_at_goal() {
        let (t, p) = curve(Vec3::ZERO, Vec3::new(0.0, 0.0, -50.0), Vec3::new(0.0, 0.0, -1.0));
        assert!((p[11] - Vec3::new(0.0, 0.5, -50.0)).length() < 1e-3, "{:?}", p[11]);
        assert!(t.z < -0.99, "{t}");
    }

    #[test]
    fn drives_and_steers_toward_the_goal() {
        let mut d = Driver::new();
        d.goal = Goal { pos: Vec3::new(20.0, 0.0, -100.0), dir: Vec3::new(0.0, 0.0, -1.0), ..Default::default() };
        d.target_speed = 30.0;
        let mut out = Output::default();
        for _ in 0..30 {
            out = d.update(&view(5.0), &tune(), 1.0 / 60.0);
        }
        assert_eq!(d.state, 2);
        assert!(out.throttle > 0.9, "{out:?}");
        assert_eq!(out.brake, 0.0);
        // The goal is to the right (+x): positive steer (the game's sign).
        assert!(out.steer > 0.0, "{out:?}");
    }

    #[test]
    fn brake_speed_reaches_the_corner_speed() {
        let t = tune();
        // At the corner itself (d = 0) the cap is the corner speed of the radius: coefficient · √r mph.
        let u = 16.0 * 25f32.sqrt() * 0.44704;
        assert!((brake_speed(-25.0, 0.0, &t) - u).abs() < 1e-3);
        // Further out, v² = u² + 2·a·d (slowing at a over d).
        let v = brake_speed(25.0, 40.0, &t);
        assert!((v * v - (u * u + 2.0 * 15.0 * 40.0)).abs() < 0.05, "{v}");
    }

    #[test]
    fn brakes_when_too_fast_for_the_goal() {
        let mut d = Driver::new();
        d.goal = Goal { pos: Vec3::new(0.0, 0.0, -30.0), dir: Vec3::new(1.0, 0.0, 0.0), ..Default::default() };
        d.target_speed = 5.0;
        let mut out = Output::default();
        for _ in 0..60 {
            out = d.update(&view(40.0), &tune(), 1.0 / 60.0);
        }
        assert!(out.brake > 0.9 && out.throttle == 0.0, "{out:?}");
    }

    #[test]
    fn reverses_from_a_goal_behind() {
        let mut d = Driver::new();
        d.t10c = 0.0;
        d.goal = Goal { pos: Vec3::new(0.0, 0.0, 3.0), dir: Vec3::Z, ..Default::default() };
        let out = d.update(&view(0.0), &tune(), 1.0 / 60.0);
        assert_eq!((d.state, out.gear), (0, -1));
    }

    #[test]
    fn corner_speed_is_capped_when_straight() {
        let v = corner_speed(Vec3::Z, Vec3::new(0.0, 0.0, -1.0), &tune());
        assert!((v - 111.76).abs() < 0.01, "{v}");
        let v90 = corner_speed(Vec3::Z, Vec3::X, &tune());
        assert!(v90 < 20.0, "{v90}");
    }
}

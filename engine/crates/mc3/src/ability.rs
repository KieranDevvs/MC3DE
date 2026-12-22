//! The special-ability gauge (X-10, abilities.md "Gauge"): the player's ability component (player +0xEC; update
//! FUN_00510500, state machine FUN_00510D88, state setter FUN_005110E0, activation FUN_00510B98 / toggle FUN_00510D10,
//! strike increments FUN_00510F80) with its `specialAbility` tune (component +0xE4) and its time warper (component
//! +0x34, the `timeWarper` FUN_0051C150 / FUN_0051C190 / FUN_0051C208 / FUN_0051C278).
//!
//! Ported effects: Zone's time warp (the game step), Roar's activation pitch push (FUN_0057B018, `roar_push`), the
//! contact callback's Zone drain and Agro strikes (FUN_002C4720, `Gauge::contact`), Agro's strike push on active
//! racers and physical traffic (FUN_002C4BE8, `Gauge::strike_push`), Agro's strike mode (FUN_002D2860 /
//! FUN_005145B8, `agro_mode`). Roar's push on the other racers (FUN_0021C8E8, `Gauge::roar_push`) and on the traffic
//! (`Gauge::roar_traffic_push`, with FUN_0021C7A0's side in `traffic`), and the strike's push on a struck
//! 18-wheeler's trailer (`Gauge::trailer_push`). Roar's shockwave FUN_001C2430 takes an object of the explosion pool
//! (`explosion`, F-17; not drawn). The charge sound (component +0x5C) is `charge_sound`.

use glam::{Mat3, Vec3};
use mc3_assets::tune::Tune;

/// Which ability (component +0x30; the vehicle setup at 0x51038C picks it from the car's vehicle class).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zone = 0,
    Agro = 1,
    Roar = 2,
}

impl Kind {
    /// The predicates FUN_004B2030 / FUN_004B2080 / FUN_004B20D8 on the vehicle class (hud.md table 0x619A40) and the
    /// `ForceITZ` flag, tried in that order; None for dirtbike 7, atv 8 and copbike 10 without `ForceITZ`.
    /// `forced`: the cheat global DAT_00619ACC (`allin` / `dfens` / `Rjnr`), which makes only its own predicate hold, for
    /// every car.
    pub fn for_class(class: usize, force_itz: bool, forced: Option<Kind>) -> Option<Kind> {
        if forced.is_some() {
            forced
        } else if force_itz || matches!(class, 0 | 2 | 6) {
            Some(Kind::Zone)
        } else if matches!(class, 1 | 3 | 9) {
            Some(Kind::Agro)
        } else if matches!(class, 4 | 5) {
            Some(Kind::Roar)
        } else {
            None
        }
    }

    /// The kind's camera tune (names DAT_0061B1C0, loaded at 0x514998).
    pub fn camera_name(self) -> &'static str {
        match self {
            Kind::Zone => "zone.camtrackcs",
            Kind::Agro => "agro.camtrackcs",
            Kind::Roar => "roar.camtrackcs",
        }
    }

    /// The tune file under `tune/vehicle/`.
    pub fn tune_name(self) -> &'static str {
        match self {
            Kind::Zone => "zone.specialability",
            Kind::Agro => "agro.specialability",
            Kind::Roar => "roar.specialability",
        }
    }
}

/// The car's entry in `tune/vehicle/vehicle.lst` (FUN_004B22C8): its class index and the `ForceITZ` flag.
pub fn vehicle_entry(text: &str, name: &str) -> Option<(usize, bool)> {
    let (mut in_vehicle, mut cur, mut class, mut itz) = (false, None::<String>, None::<usize>, false);
    let mut found = None;
    let finish = |cur: &Option<String>, class: Option<usize>, itz: bool, found: &mut Option<(usize, bool)>| {
        if cur.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            if let Some(c) = class {
                *found = Some((c, itz));
            }
        }
    };
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("Vehicle"), None) => {
                finish(&cur, class, itz, &mut found);
                (in_vehicle, cur, class, itz) = (true, None, None, false);
            }
            (Some("Manufacturer"), None) => {
                finish(&cur, class, itz, &mut found);
                (in_vehicle, cur) = (false, None);
            }
            (Some("Name"), Some(n)) if in_vehicle => cur = Some(n.to_owned()),
            (Some("Class"), Some(c)) if in_vehicle => class = crate::hud::VEHICLE_CLASSES.iter().position(|k| k.eq_ignore_ascii_case(c)),
            (Some("ForceITZ"), _) if in_vehicle => itz = true,
            _ => {}
        }
    }
    finish(&cur, class, itz, &mut found);
    found
}

/// `specialAbility` (FUN_0050FC98; abilities.md), the fields the gauge reads, with the embedded `timeWarper`.
#[derive(Clone, Debug, Default)]
pub struct AbilityTune {
    pub max_charges: i32,
    pub increase_rate: f32,
    pub decrease_rate: f32,
    pub decrease_rate_active: f32,
    /// +0x1C: the hold-off after a strike or Roar's activation (FUN_005110D0).
    pub required_delay: f32,
    pub threshold_speed: f32,
    /// +0x24 `ThresholdDist`: Roar's push radius at the full active blend (FUN_0021C8E8).
    pub threshold_dist: f32,
    /// +0x54 `PlayerAccel`: Roar's activation pitch acceleration (FUN_005110E0 → FUN_0057B018).
    pub player_accel: f32,
    pub decrease_when_slow: bool,
    /// +0x28 `Force`, +0x34 `StrikeTorque`, +0x40 `StrikeTorqueVariant`: Agro's strike push (FUN_002C4BE8).
    pub force: Vec3,
    pub strike_torque: Vec3,
    pub strike_torque_variant: Vec3,
    /// +0x4C `ShakeTime`, +0x50 `ShakeScale`: the strike's camera shake.
    pub shake_time: f32,
    pub shake_scale: f32,
    /// +0x58 `SpeedAndForceScale`: the push's `Force` z less (speed − ThresholdSpeed, at least 1) × this (the
    /// traffic push only: active bodies get no z term).
    pub speed_and_force_scale: f32,
    /// +0x5C `DelayBetweenAgroStrikes`: how long one struck object is skipped (FUN_0050F948).
    pub delay_between_strikes: f32,
    /// +0x60 `ScaleAgroBasedOnSpeed`, +0x62 `ImpactAffectsPlayer`, +0x63 `RandomSide`, +0x64 `AgroFeedback`.
    pub scale_by_speed: bool,
    pub impact_affects_player: bool,
    #[allow(dead_code)] // RandomSide flips the traffic push only
    pub random_side: bool,
    pub agro_feedback: bool,
    pub time_warp_start: f32,
    pub max_time_warp_duration: f32,
    pub prop_strike: f32,
    pub ambient_strike: f32,
    pub ped_strike: f32,
    pub opponent_strike: f32,
    pub min_gauge: f32,
    pub fov_offset: f32,
    pub dist_scale: f32,
    pub in_time: f32,
    pub out_time: f32,
    pub warp: WarpTune,
}

/// `timeWarper` (FUN_0051C4D0): +0x0C..+0x18.
#[derive(Clone, Copy, Debug, Default)]
pub struct WarpTune {
    pub duration: f32,
    pub time_warp: f32,
    pub rise: f32,
    pub fall: f32,
}

impl WarpTune {
    /// The `timeWarper` keys (also the standalone `tune/vehicle/{lookback,explosion}.timewarper`).
    pub fn from_tune(t: &Tune) -> WarpTune {
        WarpTune {
            duration: t.f32("m_rSlowMotionDuration", 0.0),
            time_warp: t.f32("m_rSlowMotionTimeWarp", 1.0),
            rise: t.f32("m_rRiseScaleTimeWarp", 0.0),
            fall: t.f32("m_rFallScaleTimeWarp", 0.0),
        }
    }
}

impl AbilityTune {
    pub fn from_tune(t: &Tune) -> AbilityTune {
        let b = |k: &str| t.f32(k, 0.0) != 0.0;
        AbilityTune {
            max_charges: t.f32("MaxAvailableCharges", 0.0) as i32,
            increase_rate: t.f32("SpecialAbilityIncreaseRate", 0.0),
            decrease_rate: t.f32("SpecialAbilityDecreaseRate", 0.0),
            decrease_rate_active: t.f32("SpecialAbilityDecreaseRateWhenActive", 0.0),
            required_delay: t.f32("RequiredDelayTime", 0.0),
            threshold_speed: t.f32("ThresholdSpeed", 0.0),
            threshold_dist: t.f32("ThresholdDist", 0.0),
            player_accel: t.f32("PlayerAccel", 0.0),
            decrease_when_slow: b("DecreaseWhenSlow"),
            force: t.vec3("Force", Vec3::ZERO),
            strike_torque: t.vec3("StrikeTorque", Vec3::ZERO),
            strike_torque_variant: t.vec3("StrikeTorqueVariant", Vec3::ZERO),
            shake_time: t.f32("ShakeTime", 0.0),
            shake_scale: t.f32("ShakeScale", 0.0),
            speed_and_force_scale: t.f32("SpeedAndForceScale", 0.0),
            delay_between_strikes: t.f32("DelayBetweenAgroStrikes", 0.0),
            scale_by_speed: b("ScaleAgroBasedOnSpeed"),
            impact_affects_player: b("ImpactAffectsPlayer"),
            random_side: b("RandomSide"),
            agro_feedback: b("AgroFeedback"),
            time_warp_start: t.f32("TimeWarpStart", 0.0),
            max_time_warp_duration: t.f32("MaxTimeWarpDuration", 0.0),
            prop_strike: t.f32("PropStrikeIncrease", 0.0),
            ambient_strike: t.f32("AmbientStrikeIncrease", 0.0),
            ped_strike: t.f32("PedStrikeIncrease", 0.0),
            opponent_strike: t.f32("OpponentStrikeIncrease", 0.0),
            min_gauge: t.f32("MinGaugeThreshold", 0.0),
            fov_offset: t.f32("FovOffset", 0.0),
            dist_scale: t.f32("DistScale", 1.0),
            in_time: t.f32("InTime", 1.0),
            out_time: t.f32("OutTime", 1.0),
            warp: WarpTune::from_tune(t),
        }
    }
}

/// The time warper (component +0x34): [0] state, [1] enabled, [2] base, [3] from, [4] to, [5] scale, [6] blend,
/// [7] elapsed, [8] rate.
#[derive(Clone, Copy, Debug)]
pub struct TimeWarper {
    /// 0 rising, 1 falling, 2 off, 3 held.
    pub state: u8,
    pub enabled: bool,
    base: f32,
    from: f32,
    to: f32,
    /// The current time scale ([5]).
    pub scale: f32,
    blend: f32,
    elapsed: f32,
    rate: f32,
}

impl TimeWarper {
    /// FUN_0051C150: off at the base scale; enabled with one local player (DAT_00619B10 +0x50 == 1).
    pub fn new(one_player: bool) -> TimeWarper {
        TimeWarper { state: 2, enabled: one_player, base: 1.0, from: 1.0, to: 1.0, scale: 1.0, blend: 0.0, elapsed: 0.0, rate: 0.0 }
    }

    /// FUN_0051C190: rise from 1.0 (DAT_00614434) to the tune's time warp at its rise rate.
    pub fn start(&mut self, t: &WarpTune) {
        self.elapsed = 0.0;
        self.from = 1.0;
        self.state = 0;
        self.rate = t.rise;
        self.blend = if self.rate <= self.elapsed { 1.0 } else { self.elapsed };
        self.to = t.time_warp;
        self.scale = t.time_warp;
        self.update(t, 0.0);
    }

    /// FUN_0051C208: fall back to the base scale at the fall rate (unless already off and disabled).
    pub fn stop(&mut self, t: &WarpTune) {
        if self.enabled || self.state != 2 {
            self.to = self.base;
            self.scale = 1.0;
            self.from = 1.0;
            self.state = 1;
            self.rate = t.fall;
            self.blend = if self.rate <= 0.0 { 1.0 } else { 0.0 };
        }
    }

    /// FUN_0051C278 (only when enabled): blend (FUN_0051C2C8: scale = from + (to − from)·sin(blend·π/2) while rising
    /// or falling), elapsed += dt, then FUN_0051C390: past the duration a held warp stops; a finished blend moves
    /// rising → held and falling → off.
    pub fn update(&mut self, t: &WarpTune, dt: f32) {
        if !self.enabled {
            return;
        }
        if self.state < 2 {
            self.blend += dt * self.rate;
            if 1.0 <= self.blend {
                self.scale = self.to;
            } else {
                let s = if 0.0 < self.blend { (self.blend * std::f32::consts::FRAC_PI_2).sin() } else { 0.0 };
                self.scale = self.from + (self.to - self.from) * s;
            }
        }
        self.elapsed += dt;
        if t.duration < self.elapsed && self.state == 3 {
            self.stop(t);
        }
        if 1.0 <= self.blend {
            match self.state {
                0 => self.state = 3,
                1 => {
                    self.elapsed = 0.0;
                    self.state = 2;
                }
                _ => {}
            }
            self.blend = 0.0;
        }
    }
}

/// What a strike hit (FUN_00510F80's type argument: 4 / 5 props, 6 / 7 ambient cars, 8 opponents, 10 peds). The city
/// props are type 4 (vtables 0x62CAE8 / 0x62C9D8, vt+0x0C FUN_005C2B98).
#[allow(dead_code)] // peds are never physics objects (no level object answers type 10)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strike {
    Prop,
    Ambient,
    Opponent,
    Ped,
}

/// The car state the gauge reads each frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct CarState {
    /// Car +0xB0 (m/s).
    pub speed: f32,
    /// Body velocity · the car's x row and · its z row (Roar's drift test).
    pub lateral_velocity: f32,
    pub velocity_along_z: f32,
    /// Wheels on the ground / wheel count.
    pub ground_ratio: f32,
    /// Car +0x150 > 0 and +0x78 > 0 (the start-line burnout with the brake held).
    pub burnout: bool,
}

/// The ability component (player +0xEC).
#[derive(Clone, Debug)]
pub struct Gauge {
    pub kind: Kind,
    pub tune: AbilityTune,
    /// +0x08.
    pub charges: i32,
    /// +0x0C: the value shown (the gauge, held while active).
    pub shown: f32,
    /// +0x10: the fill towards the next charge; 1 at activation, drained while active.
    pub value: f32,
    /// +0x14: the hold-off timer.
    pub delay: f32,
    /// +0x18: Agro's minimum-gauge timer.
    pub warp_timer: f32,
    /// +0x1C: the fill rate per second.
    pub rate: f32,
    /// +0x20 / +0x24: the camera's FOV offset and distance scale.
    pub fov_offset: f32,
    pub dist_scale: f32,
    /// +0x28: the active blend (InTime / OutTime).
    pub blend: f32,
    /// +0x2C: 0 idle, 1 filling, 2 draining, 3 active.
    pub state: u8,
    pub warper: TimeWarper,
    /// Car +0xB0 this frame, for the transitions.
    last_speed: f32,
    /// Set when Roar became active: FUN_005110E0's state 3 adds `PlayerAccel` × Ix about the body's x axis to the
    /// car body's torque once (FUN_0057B018 on car +0x68 → +0x0C, when the car has a body); taken by the game.
    pub roar_push: bool,
    /// Player +0x14C: the objects Agro struck lately (FUN_0050F948).
    pub struck: StrikeRing,
    /// Agro's strike mode, taken by the game: entering state 3 (Some(true)) sets the damage object's mode 4
    /// (FUN_002D2860(damage, 4): no collision damage) and runs the camFX `Rumble` block continuously at 1
    /// (FUN_005145B8 → FUN_00519488(1.0, camfx, 1)); state 0 (Some(false)) clears both (FUN_002D2888, FUN_005145D8).
    pub agro_mode: Option<bool>,
    /// A charge was gained: component +0x5C, the HUD sound `Hud_MC3:HUD_SPECIAL_ABILITY` (`common.txt` entry 54,
    /// `kAudSfx_SpecialAbility`: DAT_006B50C0 + 0xD8 formatted "%s:%s" with the HUD bank DAT_006B5178, `Hud_MC3`
    /// unless several local players, FUN_00207248), plays (vt+0x10); taken by the game.
    pub charge_sound: bool,
    /// The controller's flag 0x1000 (+0x28): every press turns it over (FUN_0050E578), whether or not the ability can
    /// start; Zone's state 0 clears it (FUN_0050E558). It slows the particle library's frame flag.
    pub pressed: bool,
}

/// FUN_0050F948's ring (player +0x14C): 16 (object, time) slots and a cursor (+0x80). An object struck within
/// `DelayBetweenAgroStrikes` is not pushed again.
#[derive(Clone, Debug, Default)]
pub struct StrikeRing {
    slots: [Option<(u64, f64)>; 16],
    cur: usize,
}

impl StrikeRing {
    /// True when `key` was struck less than `delay` ago; otherwise records it at `now` and returns false. From the
    /// cursor: an empty slot takes it; an expired slot (negative age or older than the delay) is cleared and the cursor
    /// moves past it; a live slot holding `key` answers true. After 17 slots the cursor's slot is overwritten.
    pub fn recent(&mut self, key: u64, now: f64, delay: f32) -> bool {
        let mut i = self.cur;
        for _ in 0..17 {
            match self.slots[i] {
                None => {
                    self.slots[i] = Some((key, now));
                    return false;
                }
                Some((k, t)) => {
                    let age = now - t;
                    if age < 0.0 || (delay as f64) < age {
                        self.cur = (i + 1) % 16;
                        self.slots[i] = None;
                    } else if k == key {
                        return true;
                    }
                }
            }
            i = (i + 1) % 16;
        }
        self.slots[self.cur] = Some((key, now));
        self.cur = (i + 1) % 16;
        false
    }
}

/// Roar's push on one vehicle (FUN_0021C8E8): a linear acceleration (world) and angular accelerations about the
/// struck body's own x / y / z axes (each × that axis's inertia as a torque).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoarPush {
    pub accel: Vec3,
    pub spin: Vec3,
}

/// Agro's strike push on one struck body (FUN_002C4BE8 for an active physics instance, argument 5 = 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrikePush {
    /// The struck body's new velocity: the player's (FUN_0057C108) plus the impulse (FUN_0057AC80) / its mass.
    pub velocity: Vec3,
    /// The struck body's angular velocity change (FUN_0057AF60 adds I_world · this to its angular momentum).
    pub spin: Vec3,
    /// The impulse's size per kg (× the struck mass: the hit sound's force, FUN_002D1860).
    pub impulse_per_kg: f32,
    /// The camera shake (duration, scale) for FUN_005145E8.
    pub shake: (f32, f32),
    /// The player's own push, an acceleration (FUN_0057AFB0 with −PlayerAccel along the car's z row).
    pub player_accel: Vec3,
}

impl Gauge {
    /// FUN_00510200 (the reset).
    pub fn new(kind: Kind, tune: AbilityTune, one_player: bool) -> Gauge {
        Gauge {
            kind,
            tune,
            charges: 0,
            shown: 0.0,
            value: 0.0,
            delay: 0.0,
            warp_timer: 0.0,
            rate: 0.0,
            fov_offset: 0.0,
            dist_scale: 1.0,
            blend: 0.0,
            state: 0,
            warper: TimeWarper::new(one_player),
            last_speed: 0.0,
            roar_push: false,
            struck: StrikeRing::default(),
            agro_mode: None,
            pressed: false,
            charge_sound: false,
        }
    }

    /// FUN_00510200 (the racer finish FUN_003F4D10 calls it on player +0xEC): no charges, idle state, every value,
    /// rate, timer and blend 0, the camera distance scale 1, the time warper re-initialised (FUN_0051C150).
    pub fn reset(&mut self) {
        self.charges = 0;
        self.set_state(0);
        self.shown = 0.0;
        self.value = 0.0;
        self.rate = 0.0;
        self.delay = 0.0;
        self.blend = 0.0;
        self.fov_offset = 0.0;
        self.warp_timer = 0.0;
        self.dist_scale = 1.0;
        self.warper = TimeWarper::new(self.warper.enabled);
    }

    /// FUN_005110E0: enter `state` (1 / 2 / 3 take the increase / decrease / active rate; 0 clears the rate and, for
    /// Zone, restores the shown value and stops the time warp; 3 starts Zone's time warp).
    pub fn set_state(&mut self, state: u8) {
        self.state = state;
        match state {
            0 => {
                self.rate = 0.0;
                self.value = self.shown;
                if self.kind == Kind::Zone {
                    self.warper.stop(&self.tune.warp);
                    self.pressed = false;
                }
                if self.kind == Kind::Agro {
                    self.agro_mode = Some(false);
                }
            }
            1 => self.rate = self.tune.increase_rate,
            2 => self.rate = self.tune.decrease_rate,
            _ => {
                self.rate = self.tune.decrease_rate_active;
                if self.kind == Kind::Zone {
                    self.warper.start(&self.tune.warp);
                }
                if self.kind == Kind::Roar {
                    self.roar_push = true;
                }
                if self.kind == Kind::Agro {
                    self.agro_mode = Some(true);
                }
            }
        }
    }

    /// FUN_00510D10, the IN_ZONE press (0x513C30): ends an active ability (the value returns to the shown one), else
    /// activates when the camera blend has returned to 0 (FUN_00510B98: needs a charge; spends it, value 1, state 3).
    pub fn toggle(&mut self) {
        self.pressed = !self.pressed;
        if self.state == 3 {
            self.set_state(0);
            self.value = self.shown;
        } else if self.blend == 0.0 && 0 < self.charges {
            self.charges -= 1;
            self.value = 1.0;
            self.set_state(3);
            if self.kind == Kind::Roar {
                self.delay = self.tune.required_delay;
            }
        }
    }

    /// The car's contact callback FUN_002C4720 (vt+0x48, run by the pair listener for every contact list before the
    /// solve, so once per physics step while touching) for one touching object: Zone, while not active, loses
    /// AmbientStrikeIncrease (traffic, types 6 / 7) or PropStrikeIncrease (type 4 props) from its value, clamped to
    /// 0..1 and shown at once; Agro strikes (FUN_00511F78) on every contact.
    pub fn contact(&mut self, what: Strike, speed: f32) {
        if self.kind == Kind::Zone && self.state != 3 {
            let dec = match what {
                Strike::Ambient => Some(self.tune.ambient_strike),
                Strike::Prop => Some(self.tune.prop_strike),
                _ => None,
            };
            if let Some(dec) = dec {
                self.value = (self.value - dec).clamp(0.0, 1.0);
                self.shown = self.value;
            }
        }
        if self.kind == Kind::Agro {
            self.strike(what, speed);
        }
    }

    /// Agro active (kind 1, state 3): the contact callback pushes traffic and active bodies (FUN_002C4BE8).
    pub fn agro_active(&self) -> bool {
        self.kind == Kind::Agro && self.state == 3
    }

    /// FUN_002C4BE8: unless `key` was struck lately (FUN_0050F948), the struck body takes the player's velocity plus
    /// `Force` along the player's axes / 30 (FUN_0057C108, then the impulse mass / 30 · force through FUN_0057AC80).
    /// For a racer (`racer`, argument 5 = archetype TypeFlags & 0xC) the z term is 0 and the body also turns by
    /// `StrikeTorque` ± `StrikeTorqueVariant` (three draws on the simulation seed; the y term takes the sign of the
    /// struck body's ω.y when that is negative). For traffic (argument 5 = 0) there is no turn and no draw, the z term
    /// is `Force.z` − max(speed − ThresholdSpeed, 1) · `SpeedAndForceScale` (speed: car +4 → +0xB0) and, after the
    /// speed scaling, `RandomSide` takes one draw and an odd one negates the x term. With `ScaleAgroBasedOnSpeed`
    /// force, turn and shake scale are × min(speed / ThresholdSpeed, 1).
    #[allow(clippy::too_many_arguments)]
    pub fn strike_push(&mut self, key: u64, now: f64, speed: f32, player_rot: Mat3, player_vel: Vec3, struck_wy: f32, racer: bool, rng: &mut crate::engine_sound::Lcg) -> Option<StrikePush> {
        if self.struck.recent(key, now, self.tune.delay_between_strikes) {
            return None;
        }
        let t = &self.tune;
        let k = if speed <= 0.0 { 0.0 } else if t.threshold_speed <= speed { 1.0 } else { speed / t.threshold_speed };
        let draw = |rng: &mut crate::engine_sound::Lcg, v: f32| rng.next01() * (v + v) - v;
        let (v, st) = (t.strike_torque_variant, t.strike_torque);
        let mut spin = Vec3::ZERO;
        let mut force = Vec3::new(t.force.x, t.force.y, 0.0);
        if racer {
            spin.y = if struck_wy < 0.0 { -st.y } else { st.y };
            spin.x = st.x + draw(rng, v.x);
            spin.y += draw(rng, v.y);
            spin.z = st.z + draw(rng, v.z);
        } else {
            force.z = t.force.z - (speed - t.threshold_speed).max(1.0) * t.speed_and_force_scale;
        }
        let mut shake = (t.shake_time, t.shake_scale);
        if t.scale_by_speed {
            force *= k;
            spin *= k;
            shake.1 *= k;
        }
        if !racer && t.random_side && rng.next() % 2 != 0 {
            force.x = -force.x;
        }
        let push = player_rot * force / 30.0;
        Some(StrikePush {
            velocity: player_vel + push,
            spin,
            impulse_per_kg: push.length(),
            shake,
            player_accel: player_rot.col(2) * -t.player_accel,
        })
    }

    /// FUN_002C4BE8's argument 6, a struck 18-wheeler's trailer body (the hitch's B, after the cab's push): unless the
    /// strike ring holds `key` (FUN_0050F948, which records it), its velocity becomes the player's (FUN_0057C108) plus
    /// the cab's impulse (FUN_0057AC80 with the same J = m_cab · push) over its own mass. `push` is the cab's
    /// velocity change ([`StrikePush::velocity`] less the player's velocity).
    pub fn trailer_push(&mut self, key: u64, now: f64, player_vel: Vec3, push: Vec3, cab_mass: f32, trailer_mass: f32) -> Option<Vec3> {
        if self.struck.recent(key, now, self.tune.delay_between_strikes) || trailer_mass <= 0.0 {
            return None;
        }
        Some(player_vel + push * (cab_mass / trailer_mass))
    }

    /// Roar active (kind 2, state 3): the traffic update's push FUN_0021C8E8 runs each frame.
    pub fn roar_active(&self) -> bool {
        self.kind == Kind::Roar && self.state == 3
    }

    /// FUN_0021C8E8 for one other vehicle (type 8; traffic, type 6, is [`Self::roar_traffic_push`]): within ThresholdDist × the active blend of the player car (3-D distance; the query reaches 10 m
    /// further), no more than 5 m behind it (−z row · the x-z offset > −5), and not pushed within
    /// `DelayBetweenAgroStrikes` (the ring FUN_0050F948): s = −1 when its yaw rate ω.y is negative, else 1; one draw
    /// r = 2u − 1 on the simulation seed; the result's accelerations go to the struck body as mass-scaled forces
    /// (FUN_0057AFB0 with s·Force.x along its x row + Force.z along its z row, FUN_0057B000 with Force.y up) and
    /// inertia-scaled torques about its own axes (FUN_0057B018 x: s·tx, FUN_0057B0E8 y: s·ty, FUN_0057B080 z: −s·tz,
    /// t = (StrikeTorque + r · StrikeTorqueVariant) × SpeedAndForceScale).
    #[allow(clippy::too_many_arguments)]
    pub fn roar_push(&mut self, key: u64, now: f64, player_pos: Vec3, player_rot: Mat3, pos: Vec3, rot: Mat3, wy: f32, rng: &mut crate::engine_sound::Lcg) -> Option<RoarPush> {
        if !self.roar_reach(player_pos, player_rot, pos) {
            return None;
        }
        if self.struck.recent(key, now, self.tune.delay_between_strikes) {
            return None;
        }
        let t = &self.tune;
        let s = if wy < 0.0 { -1.0 } else { 1.0 };
        let u = rng.next01();
        let k = u + u - 1.0;
        let tq = (t.strike_torque + t.strike_torque_variant * k) * t.speed_and_force_scale;
        Some(RoarPush {
            accel: rot.col(0) * (t.force.x * s) + rot.col(2) * t.force.z + Vec3::Y * t.force.y,
            spin: Vec3::new(tq.x * s, tq.y * s, -tq.z * s),
        })
    }

    /// FUN_0021C8E8's tests for any vehicle: within ThresholdDist × the active blend of the player car (3-D) and no
    /// more than 5 m behind it (−z row · the x-z offset > −5).
    pub fn roar_reach(&self, player_pos: Vec3, player_rot: Mat3, pos: Vec3) -> bool {
        let r = self.tune.threshold_dist * self.blend;
        let d = pos - player_pos;
        let z = player_rot.col(2);
        -5.0 < -(z.x * d.x + z.z * d.z) && d.length_squared() <= r * r
    }

    /// FUN_0021C8E8's traffic branch (type 6) for a car in reach with a vehicle and speed +0xEC over 10 m/s: None when
    /// its body (vehicle +0xA0, `key`) was pushed within `DelayBetweenAgroStrikes` (the ring FUN_0050F948); else the
    /// push, which only a car of pool category 0, 2 or 3 (`strike`) gets: mass-scaled forces Force.x · side along its
    /// x row + Force.z along its z row (FUN_0057AFB0) and Force.y up (FUN_0057B000), one draw u on the simulation seed,
    /// k = 2u − 1, t = StrikeTorque + k · StrikeTorqueVariant (not scaled by SpeedAndForceScale here, unlike the racers'
    /// branch: 0x21CD5C..0x21CE60), inertia-scaled torques t.y · side about y, t.x · side about x, −t.z · side about z.
    /// Either way the push counts for the rumble.
    #[allow(clippy::too_many_arguments)]
    pub fn roar_traffic_push(&mut self, key: u64, now: f64, side: f32, rot: Mat3, strike: bool, rng: &mut crate::engine_sound::Lcg) -> Option<Option<RoarPush>> {
        if self.struck.recent(key, now, self.tune.delay_between_strikes) {
            return None;
        }
        if !strike {
            return Some(None);
        }
        let t = &self.tune;
        let u = rng.next01();
        let k = u + u - 1.0;
        let tq = t.strike_torque + t.strike_torque_variant * k;
        Some(Some(RoarPush {
            accel: rot.col(0) * (t.force.x * side) + rot.col(2) * t.force.z + Vec3::Y * t.force.y,
            spin: Vec3::new(tq.x * side, tq.y * side, -tq.z * side),
        }))
    }

    /// FUN_00510F80 (through FUN_00511F78 from the contact callback): outside the hold-off, below the charge cap and
    /// not active, a strike adds its increase × min(speed / ThresholdSpeed, 1) (FUN_00510F28) to the value.
    pub fn strike(&mut self, what: Strike, speed: f32) {
        if !(self.delay <= 1e-5 && self.charges < self.tune.max_charges && self.state != 3) {
            return;
        }
        self.delay = self.tune.required_delay;
        let inc = match what {
            Strike::Prop => self.tune.prop_strike,
            Strike::Ambient => self.tune.ambient_strike,
            Strike::Opponent => self.tune.opponent_strike,
            Strike::Ped => self.tune.ped_strike,
        };
        let k = if speed <= 0.0 { 0.0 } else if self.tune.threshold_speed <= speed { 1.0 } else { speed / self.tune.threshold_speed };
        self.value += inc * k;
        self.shown = self.value;
    }

    /// FUN_00510D88: the idle / filling / draining transitions by speed (not while active), then the end of an
    /// emptied gauge.
    fn transitions(&mut self, speed: f32) {
        let t = self.tune.threshold_speed;
        if self.state != 3 {
            let fast = match self.kind {
                Kind::Agro => None,
                _ => Some(t < speed),
            };
            match fast {
                Some(true) => {
                    if self.state != 1 {
                        self.set_state(1);
                    }
                    return;
                }
                Some(false) => {
                    if 0.0 < self.value {
                        if self.state != 2 {
                            self.set_state(2);
                        }
                        return;
                    }
                }
                None => {
                    if 0.0 < self.value {
                        if t <= speed || !self.tune.decrease_when_slow {
                            self.set_state(0);
                        } else if self.state != 2 {
                            self.set_state(2);
                        }
                        return;
                    }
                }
            }
        }
        if self.value <= 1e-5 && self.warp_timer == 0.0 && self.rate < 0.0 && self.state != 0 {
            self.set_state(0);
        }
    }

    /// FUN_00510500, once a frame: `dt` = DAT_00618E20 (the time-warped step), `real_dt` = DAT_00618E54 (the frame
    /// time) for the active blend, the warper and Agro's timer.
    pub fn update(&mut self, car: &CarState, dt: f32, real_dt: f32) {
        self.last_speed = car.speed;
        // The active blend.
        if self.state == 3 {
            self.blend = (self.blend + real_dt / self.tune.in_time).min(1.0);
        } else {
            self.blend = (self.blend - real_dt / self.tune.out_time).max(0.0);
        }
        match self.kind {
            Kind::Zone => {
                self.warper.update(&self.tune.warp.clone(), real_dt);
                if self.warper.state == 1 && self.state == 3 {
                    self.set_state(0);
                }
            }
            Kind::Agro => {
                if self.value <= self.tune.min_gauge && self.state == 3 {
                    self.value = self.tune.min_gauge;
                    if self.tune.min_gauge == 0.0 && self.warp_timer == 0.0 {
                        self.warp_timer = self.tune.max_time_warp_duration + self.tune.time_warp_start;
                    } else {
                        self.rate = 0.0;
                    }
                }
                self.warper.update(&self.tune.warp.clone(), real_dt);
                if self.warp_timer != 0.0 {
                    self.warp_timer -= real_dt;
                    if self.warp_timer < (self.tune.max_time_warp_duration - self.tune.time_warp_start).abs() {
                        self.warper.start(&self.tune.warp.clone());
                    }
                    if 0.0 < self.warp_timer {
                        return self.tick_delay(dt);
                    }
                    self.value = 0.0;
                    self.warper.stop(&self.tune.warp.clone());
                    self.warp_timer = 0.0;
                    self.rate = -1e-5;
                }
            }
            Kind::Roar => {
                if self.value == 0.0 && self.state != 0 {
                    self.set_state(0);
                }
                if self.state != 3 {
                    // Fill while drifting forward: more than 1 m/s forward (−v·z), |v·x| above ThresholdSpeed, not in
                    // the start-line burnout, over half the wheels down (and the owner +0x24 → +0x2C clear).
                    self.rate = if 1.0 < -car.velocity_along_z
                        && self.tune.threshold_speed < car.lateral_velocity.abs()
                        && !car.burnout
                        && 0.51 < car.ground_ratio
                    {
                        self.tune.increase_rate.min(1.0)
                    } else {
                        0.0
                    };
                }
            }
        }
        self.tick_delay(dt);
    }

    fn tick_delay(&mut self, dt: f32) {
        if 1e-5 < self.delay {
            self.shown = self.shown.clamp(0.0, 1.0);
            self.delay = (self.delay - dt).max(0.0);
            return;
        }
        self.transitions(self.last_speed);
        if self.charges < self.tune.max_charges {
            self.value += self.rate * dt;
        }
        if 1.0 <= self.value {
            // The charge sound's vt+0x10 (component +0x5C).
            self.charge_sound = true;
            self.value = 0.0;
            self.charges += 1;
        } else if self.value < 0.0 {
            self.value = 0.0;
        }
        if self.state != 3 {
            self.shown = self.value;
        }
        let c = |b: f32| if 0.0 < b { if b < 1.0 { (b * std::f32::consts::PI).cos() } else { -1.0 } } else { 1.0 };
        self.fov_offset = self.tune.fov_offset * (1.0 - c(self.blend)) * 0.5;
        self.dist_scale = (self.tune.dist_scale - 1.0) * (1.0 - c(self.blend)) * 0.5 + 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tune(name: &str) -> Option<AbilityTune> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/vehicle").join(name);
        Tune::load(p).ok().map(|t| AbilityTune::from_tune(&t))
    }

    #[test]
    fn ability_by_class() {
        assert_eq!(Kind::for_class(2, false, None), Some(Kind::Zone));
        assert_eq!(Kind::for_class(3, true, None), Some(Kind::Zone));
        assert_eq!(Kind::for_class(3, false, None), Some(Kind::Agro));
        assert_eq!(Kind::for_class(4, false, None), Some(Kind::Roar));
        assert_eq!(Kind::for_class(7, false, None), None);
        // The `dfens` cheat: Agro for every car, even a dirtbike or a ForceITZ car.
        assert_eq!(Kind::for_class(7, false, Some(Kind::Agro)), Some(Kind::Agro));
        assert_eq!(Kind::for_class(3, true, Some(Kind::Roar)), Some(Kind::Roar));
    }

    #[test]
    fn zone_fills_with_speed_and_spends_a_charge() {
        let Some(t) = tune("zone.specialability") else { return };
        let mut g = Gauge::new(Kind::Zone, t.clone(), true);
        let fast = CarState { speed: t.threshold_speed + 5.0, ..Default::default() };
        // 0.07 per second: a charge after about 14.3 s above ThresholdSpeed.
        for _ in 0..(15.0 * 60.0) as usize {
            g.update(&fast, 1.0 / 60.0, 1.0 / 60.0);
        }
        assert_eq!(g.charges, 1);
        assert_eq!(g.state, 1);
        g.toggle();
        assert_eq!((g.charges, g.state, g.value), (0, 3, 1.0));
        assert_eq!(g.warper.state, 0);
        // Active: the value drains at DecreaseRateWhenActive (−0.95/s), so the ability ends after about a second.
        for _ in 0..90 {
            g.update(&fast, 1.0 / 60.0, 1.0 / 60.0);
        }
        assert_ne!(g.state, 3);
        assert!(g.blend < 1.0);
    }

    #[test]
    fn roar_activation_asks_for_the_pitch_push() {
        let Some(t) = tune("roar.specialability") else { return };
        assert_eq!(t.player_accel, 30.0);
        let mut g = Gauge::new(Kind::Roar, t, true);
        g.charges = 1;
        g.toggle();
        assert_eq!(g.state, 3);
        assert!(std::mem::take(&mut g.roar_push));
        let mut z = Gauge::new(Kind::Zone, g.tune.clone(), true);
        z.set_state(3);
        assert!(!z.roar_push);
    }

    #[test]
    fn zone_warps_time() {
        let Some(t) = tune("zone.specialability") else { return };
        let mut g = Gauge::new(Kind::Zone, t.clone(), true);
        g.charges = 1;
        g.toggle();
        let fast = CarState { speed: t.threshold_speed + 5.0, ..Default::default() };
        // Rising at m_rRiseScaleTimeWarp (≈ 2/s): held at m_rSlowMotionTimeWarp after about half a second of real time.
        let mut scale = 1.0;
        for _ in 0..40 {
            g.update(&fast, scale / 60.0, 1.0 / 60.0);
            scale = g.warper.scale.min(1.0);
        }
        assert_eq!(g.warper.state, 3);
        assert!((scale - t.warp.time_warp).abs() < 1e-4, "{scale}");
        // The value drains by the warped step, so Zone lasts longer in real time; when it ends the warp falls back.
        for _ in 0..600 {
            g.update(&fast, scale / 60.0, 1.0 / 60.0);
            scale = g.warper.scale.min(1.0);
        }
        assert_ne!(g.state, 3);
        assert_eq!(scale, 1.0);
        // The racer finish's reset (FUN_00510200).
        g.charges = 2;
        g.value = 0.5;
        g.reset();
        assert_eq!((g.charges, g.state, g.value, g.dist_scale), (0, 0, 0.0, 1.0));
    }

    #[test]
    fn strikes_fill_agro() {
        let Some(t) = tune("agro.specialability") else { return };
        let mut g = Gauge::new(Kind::Agro, t.clone(), true);
        g.strike(Strike::Ambient, t.threshold_speed);
        assert!((g.value - t.ambient_strike).abs() < 1e-6);
        // Half the threshold speed: half the increase (after the hold-off).
        g.delay = 0.0;
        g.strike(Strike::Prop, t.threshold_speed * 0.5);
        assert!((g.value - t.ambient_strike - t.prop_strike * 0.5).abs() < 1e-6);
    }

    /// FUN_0050E578 / FUN_0050E558: a press flips the flag even without a charge; ending Zone clears it.
    #[test]
    fn every_press_turns_the_flag_over() {
        let Some(t) = tune("zone.specialability") else { return };
        let mut g = Gauge::new(Kind::Zone, t, true);
        g.charges = 0;
        g.toggle();
        assert!(g.pressed && g.state != 3);
        g.toggle();
        assert!(!g.pressed);
        g.charges = 1;
        g.toggle();
        assert!(g.pressed && g.state == 3);
        g.toggle();
        assert!(!g.pressed && g.state == 0);
        g.pressed = true;
        g.set_state(0);
        assert!(!g.pressed);
    }

    #[test]
    fn contacts_drain_zone_and_strike_agro() {
        let Some(t) = tune("zone.specialability") else { return };
        let mut g = Gauge::new(Kind::Zone, t.clone(), true);
        g.value = 0.5;
        g.contact(Strike::Prop, 0.0);
        assert!((g.value - (0.5 - t.prop_strike)).abs() < 1e-6 && g.shown == g.value);
        // Opponents do not drain Zone; the value never goes below 0.
        g.contact(Strike::Opponent, 0.0);
        for _ in 0..20 {
            g.contact(Strike::Ambient, 0.0);
        }
        assert_eq!(g.value, 0.0);
        let Some(a) = tune("agro.specialability") else { return };
        let mut g = Gauge::new(Kind::Agro, a.clone(), true);
        g.contact(Strike::Opponent, a.threshold_speed);
        assert!((g.value - a.opponent_strike).abs() < 1e-6);
    }

    #[test]
    fn agro_push_and_its_hold_off() {
        let Some(a) = tune("agro.specialability") else { return };
        let mut g = Gauge::new(Kind::Agro, a.clone(), true);
        let mut rng = crate::engine_sound::Lcg::new(1);
        let p = g.strike_push(7, 10.0, 30.0, Mat3::IDENTITY, Vec3::new(0.0, 0.0, 20.0), -1.0, true, &mut rng).unwrap();
        // Force (245.75, 100, −500): x and y along the player's axes / 30; no z term for an active body.
        assert!((p.velocity - Vec3::new(a.force.x / 30.0, a.force.y / 30.0, 20.0)).length() < 1e-4);
        // StrikeTorque y (70) follows the struck body's negative yaw rate; no variant.
        assert_eq!(p.spin, Vec3::new(0.0, -a.strike_torque.y, 0.0));
        assert_eq!(p.shake, (a.shake_time, a.shake_scale));
        // The same object again within DelayBetweenAgroStrikes (3 s) is skipped; another one is not; later it is again.
        assert!(g.strike_push(7, 11.0, 30.0, Mat3::IDENTITY, Vec3::ZERO, 0.0, true, &mut rng).is_none());
        assert!(g.strike_push(8, 11.0, 30.0, Mat3::IDENTITY, Vec3::ZERO, 0.0, true, &mut rng).is_some());
        assert!(g.strike_push(7, 13.5, 30.0, Mat3::IDENTITY, Vec3::ZERO, 0.0, true, &mut rng).is_some());
    }

    #[test]
    fn agro_push_on_traffic() {
        let Some(a) = tune("agro.specialability") else { return };
        let mut g = Gauge::new(Kind::Agro, a.clone(), true);
        // Seed 1: the first draw (1 · 0x343FD + 0x269EC3 = 0x29E2C0 → 41) is odd, so RandomSide negates x.
        let mut rng = crate::engine_sound::Lcg::new(1);
        let p = g.strike_push(9, 0.0, 30.0, Mat3::IDENTITY, Vec3::ZERO, -1.0, false, &mut rng).unwrap();
        // Force.z (−500) less max(speed − ThresholdSpeed, 1) · SpeedAndForceScale (0); no turn.
        assert_eq!(a.speed_and_force_scale, 0.0);
        assert!((p.velocity - Vec3::new(-a.force.x, a.force.y, a.force.z) / 30.0).length() < 1e-4, "{:?}", p.velocity);
        assert_eq!(p.spin, Vec3::ZERO);
    }

    #[test]
    fn roar_pushes_traffic_by_category_without_the_speed_scale() {
        let mut g = Gauge::new(Kind::Roar, AbilityTune::default(), true);
        g.tune.force = Vec3::new(1.0, 2.0, 3.0);
        g.tune.strike_torque = Vec3::new(4.0, 5.0, 6.0);
        g.tune.speed_and_force_scale = 10.0;
        g.tune.delay_between_strikes = 0.5;
        let id = Mat3::IDENTITY;
        let mut rng = crate::engine_sound::Lcg::default();
        // A bus (category 1) is not pushed but counts (the ring and the rumble).
        assert_eq!(g.roar_traffic_push(1, 0.0, 1.0, id, false, &mut rng), Some(None));
        assert_eq!(g.roar_traffic_push(1, 0.1, 1.0, id, false, &mut rng), None);
        let p = g.roar_traffic_push(2, 0.0, -1.0, id, true, &mut rng).unwrap().unwrap();
        assert_eq!(p.accel, Vec3::new(-1.0, 2.0, 3.0));
        assert_eq!(p.spin, Vec3::new(-4.0, -5.0, 6.0));
    }

    #[test]
    fn roar_pushes_vehicles_ahead_within_its_radius() {
        let Some(t) = tune("roar.specialability") else { return };
        let mut g = Gauge::new(Kind::Roar, t.clone(), true);
        g.blend = 0.5;
        let mut rng = crate::engine_sound::Lcg::new(1);
        let id = Mat3::IDENTITY;
        // The car faces −z: 40 m ahead is inside 100 × 0.5; 60 m ahead and 10 m behind are not.
        assert!(g.roar_push(1, 0.0, Vec3::ZERO, id, Vec3::new(0.0, 0.0, -60.0), id, 0.0, &mut rng).is_none());
        assert!(g.roar_push(2, 0.0, Vec3::ZERO, id, Vec3::new(0.0, 0.0, 10.0), id, 0.0, &mut rng).is_none());
        let p = g.roar_push(3, 0.0, Vec3::ZERO, id, Vec3::new(0.0, 0.0, -40.0), id, -1.0, &mut rng).unwrap();
        // Force (200, 20, 0) with s = −1; StrikeTorque (0, −30, −20) × 4.5 (the z variant 5 × r).
        assert!((p.accel - Vec3::new(-t.force.x, t.force.y, 0.0)).length() < 1e-4);
        assert!((p.spin.y - 30.0 * 4.5).abs() < 1e-3 && p.spin.x == 0.0);
        assert!(g.roar_push(3, 1.0, Vec3::ZERO, id, Vec3::new(0.0, 0.0, -40.0), id, -1.0, &mut rng).is_none());
    }

    #[test]
    fn a_gained_charge_asks_for_its_sound() {
        let Some(t) = tune("zone.specialability") else { return };
        let mut g = Gauge::new(Kind::Zone, t.clone(), true);
        g.value = 0.999;
        g.rate = 1.0;
        g.state = 1;
        let car = CarState { speed: t.threshold_speed + 1.0, ..Default::default() };
        g.update(&car, 0.1, 0.1);
        assert_eq!((g.charges, g.charge_sound), (1, true));
    }

    #[test]
    fn agro_activation_asks_for_the_strike_mode() {
        let Some(a) = tune("agro.specialability") else { return };
        let mut g = Gauge::new(Kind::Agro, a, true);
        g.charges = 1;
        g.toggle();
        assert_eq!((g.state, g.agro_mode.take()), (3, Some(true)));
        g.toggle();
        assert_eq!((g.state, g.agro_mode.take()), (0, Some(false)));
    }
}

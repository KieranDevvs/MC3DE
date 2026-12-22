//! The race path's pre-race hold (FUN_003FA660, run by the race path's vt+0x18 FUN_00414B28 for a racer the race
//! clock has not reached, FUN_004031D0): the idle wiggle (+0x15D, FUN_003FA3E8), the launch (+0x134, FUN_003FA318),
//! the revs from the `tune/audio/prerace/prerace.data` curves (+0x14C..+0x158, FUN_003FA4E8) and the stop flag
//! (+0x15C). FUN_004032A8 hands them to the AI driver: +0x11C launch, +0x11E stop with throttle +0x124, +0x11D the
//! wiggle, which FUN_00417218 turns into the car's hydraulics demo modes (`Hydraulics::ai_wiggle`).

use crate::audio_mix::MixCurve;

/// The globals the racers share: DAT_00618AF8 (a racer is revving) and DAT_00618B10 (the last curve picked, −1 at
/// boot).
#[derive(Clone, Debug, Default)]
pub struct Shared {
    pub revving: bool,
    pub last_curve: Option<usize>,
}

/// One racer's hold state (race path fields).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hold {
    /// +0x15D: the wiggle (0..2) or −1.
    pub wiggle: i8,
    /// +0x144: the wiggle's time left; +0x148: the wait before the next.
    wiggle_left: f32,
    wiggle_wait: f32,
    /// +0x134: launch (the driver's +0x11C).
    pub launch: bool,
    /// +0x14C: the rev's time left, +0x150 its throttle, +0x154 the wait before the next, +0x158 its curve.
    rev_left: f32,
    pub rev_throttle: f32,
    rev_wait: f32,
    rev_curve: Option<usize>,
    /// +0x15C: stop (the driver's +0x11E).
    pub stop: bool,
    /// +0x168: the clock time the launch starts.
    pub launch_at: f32,
    /// FUN_003FDA50 on +0x160 (100·r; nothing advances it): this path's rider wheelies when it is below 10 modulo 16.
    pub wheelies: bool,
}

/// What the hold asks of the driver (FUN_00417300's forced modes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// +0x11C: throttle 1, handbrake 1, brake 0, steer +0x128 (path +0x138, 0 from the reset), gear 2, state 2.
    Launch,
    /// +0x11E: brake 1, handbrake 0, steer 0, throttle +0x124, gear 1, state 1.
    Stop(f32),
    /// FUN_00417C10 toward the goal (the car itself, speed 0).
    Drive,
}

/// The shared stream's draws (DAT_006D5550): `r()` is (x >> 16 & 0x7FFF) / 32768.
fn draw_int(r: &mut dyn FnMut() -> f32) -> u32 {
    (r() * 32768.0) as u32
}

/// FUN_003F95A0: 0.5 + 9.5·r, + 5 when a second draw is below 0.4.
fn wait_a(r: &mut dyn FnMut() -> f32) -> f32 {
    let v = r() * 9.5 + 0.5;
    if r() < 0.4 { v + 5.0 } else { v }
}

/// FUN_003F9688: 0.5 + 9.5·r, + 10 when a second draw is below 0.6.
fn wiggle_wait(r: &mut dyn FnMut() -> f32) -> f32 {
    let v = r() * 9.5 + 0.5;
    if r() < 0.6 { v + 10.0 } else { v }
}

/// FUN_003F9858: 0.25 + 0.25·r (its second draw's + 1.5 needs a draw below 0, never).
fn rev_wait(r: &mut dyn FnMut() -> f32) -> f32 {
    let v = r() * 0.25 + 0.25;
    r();
    v
}

/// FUN_002049C0: a curve's length, its last piece's end x (0 without a curve).
fn length(c: Option<&MixCurve>) -> f32 {
    c.and_then(|c| c.pieces.last()).map_or(0.0, |p| p.end_x)
}

impl Hold {
    /// FUN_003F9E78's part: FUN_003FA048 (+0x15D = −1, +0x140 FUN_003F95A0, +0x144 = 0, +0x148 FUN_003F9688,
    /// +0x15C / +0x14C = 0, +0x154 FUN_003F9858, +0x150 / +0x158 = 0, +0x160 = 100·r), then +0x168 = −2.6 + 0.8·r.
    pub fn reset(r: &mut dyn FnMut() -> f32) -> Hold {
        let mut h = Hold::reset_fields(r);
        h.launch_at = r() * 0.8 - 2.6;
        h
    }

    /// FUN_003FA048 alone (the cop path reset FUN_004111B0 runs it again after FUN_003F9E78): the wiggle, rev and stop
    /// fields and their waits drawn afresh; the launch time +0x168 is kept.
    pub fn rearm(&mut self, r: &mut dyn FnMut() -> f32) {
        let launch_at = self.launch_at;
        *self = Hold::reset_fields(r);
        self.launch_at = launch_at;
    }

    fn reset_fields(r: &mut dyn FnMut() -> f32) -> Hold {
        let _t140 = wait_a(r);
        let wiggle_wait = wiggle_wait(r);
        let rev_wait = rev_wait(r);
        let mut t160 = r() * 100.0;
        while 16.0 < t160 {
            t160 -= 16.0;
        }
        Hold { wiggle: -1, wiggle_left: 0.0, wiggle_wait, launch: false, rev_left: 0.0, rev_throttle: 0.0, rev_wait, rev_curve: None, stop: false, launch_at: 0.0, wheelies: t160 < 10.0 }
    }

    /// FUN_003FA660 for one frame of `dt` at race clock `clock`, the racer's start time `start`; `launch_ok` is
    /// FUN_003FA318's mode test (DAT_00619B00 ≠ 2 or the unlock 0x13, FUN_004D4958).
    pub fn update(&mut self, clock: f32, start: f32, dt: f32, curves: &[MixCurve], shared: &mut Shared, launch_ok: bool, r: &mut dyn FnMut() -> f32) {
        self.wiggle_step(clock, dt, r);
        // FUN_003FA318 (DAT_006D4F20 is only ever cleared).
        self.launch = launch_ok && self.launch_at < clock;
        self.rev_step(clock, dt, curves, shared, r);
        self.stop = false;
        if self.launch {
            self.rev_throttle = 0.0;
        }
        if start - 1.25 < clock {
            self.stop = true;
            self.rev_throttle = 1.0;
        } else if 0.0 < self.rev_left {
            self.stop = true;
        }
        if self.wiggle != -1 {
            self.rev_throttle = 0.0;
            self.launch = false;
            self.stop = false;
        }
    }

    /// FUN_003FA3E8.
    fn wiggle_step(&mut self, clock: f32, dt: f32, r: &mut dyn FnMut() -> f32) {
        if -2.5 < clock {
            self.wiggle_left = 0.0;
            self.wiggle = -1;
            return;
        }
        if 0.0 < self.wiggle_left {
            self.wiggle_left -= dt;
            if self.wiggle_left <= 0.0 {
                self.wiggle_left = 0.0;
                self.wiggle = -1;
                self.wiggle_wait = wiggle_wait(r);
            } else if self.wiggle == -1 {
                // FUN_003F97F0.
                self.wiggle = (draw_int(r) % 3) as i8;
            }
        }
        if 0.0 < self.wiggle_wait {
            self.wiggle_wait -= dt;
            if self.wiggle_wait < 0.0 {
                // FUN_003F9768.
                self.wiggle_left = r() * 2.2 + 0.8;
                self.wiggle_wait = 0.0;
            }
        }
    }

    /// FUN_003FA4E8.
    fn rev_step(&mut self, clock: f32, dt: f32, curves: &[MixCurve], shared: &mut Shared, r: &mut dyn FnMut() -> f32) {
        if -1.0 < clock {
            self.rev_left = 0.0;
            return;
        }
        let curve = |i: Option<usize>| i.and_then(|i| curves.get(i));
        if 0.0 < self.rev_left {
            self.rev_left -= dt;
            self.rev_throttle = match curve(self.rev_curve) {
                None => 0.0,
                Some(c) => c.eval(length(Some(c)) - self.rev_left).0,
            };
            if self.rev_left <= 0.0 {
                self.rev_left = 0.0;
                self.rev_wait = rev_wait(r);
                shared.revving = false;
            }
        }
        if 0.0 < self.rev_wait {
            self.rev_wait -= dt;
            if self.rev_wait <= 0.0 {
                if !shared.revving {
                    // FUN_003F9928: the first pick is random, the later ones the next curve.
                    self.rev_curve = if curves.is_empty() {
                        None
                    } else {
                        let u = match shared.last_curve {
                            None => draw_int(r) as usize,
                            Some(l) => l + 1,
                        };
                        shared.last_curve = Some(u % curves.len());
                        shared.last_curve
                    };
                    match curve(self.rev_curve) {
                        None => {
                            self.rev_throttle = 0.0;
                            self.rev_left = 0.0;
                        }
                        Some(c) => {
                            self.rev_left = length(Some(c));
                            self.rev_throttle = c.eval(length(Some(c)) - self.rev_left).0;
                            shared.revving = true;
                        }
                    }
                    self.rev_wait = 0.0;
                } else {
                    self.rev_wait = rev_wait(r);
                }
            }
        }
    }

    /// The driver's forced mode (FUN_00417300 checks +0x11C first, the launch only when DAT_00619B00 ≠ 2 or the car's
    /// +0x14C bit 2 is set).
    pub fn mode(&self, launch_ok: bool) -> Mode {
        if self.launch && launch_ok {
            Mode::Launch
        } else if self.stop {
            Mode::Stop(self.rev_throttle)
        } else {
            Mode::Drive
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_sound::Lcg;

    fn curve() -> MixCurve {
        MixCurve { pieces: vec![MixCurve::fit([0.0, 0.0, 0.2, 0.35, 0.4, 1.0]), MixCurve::fit([0.4, 1.0, 0.5, 0.9, 1.0, 0.0])] }
    }

    #[test]
    fn launch_follows_its_time_and_the_stop_revs_in_the_last_1_25_s() {
        let mut lcg = Lcg::new(7);
        let mut r = || lcg.next01();
        let mut h = Hold::reset(&mut r);
        assert!((-2.6..-1.8).contains(&h.launch_at));
        let mut sh = Shared::default();
        // Past −2.5 the wiggle is off; before the launch time and outside the last 1.25 s: driving (no rev before −1
        // without a curve pick due).
        h.update(h.launch_at - 0.05, 0.0, 1.0 / 60.0, &[], &mut sh, true, &mut r);
        assert_eq!(h.wiggle, -1);
        assert_eq!(h.mode(true), Mode::Drive);
        h.update(h.launch_at + 0.05, 0.0, 1.0 / 60.0, &[], &mut sh, true, &mut r);
        assert_eq!(h.mode(true), Mode::Launch);
        // Launch not allowed: the stop flag with throttle 0 until the last 1.25 s, then throttle 1.
        h.update(-1.5, 0.0, 1.0 / 60.0, &[], &mut sh, false, &mut r);
        assert_eq!(h.mode(false), Mode::Drive);
        h.update(-1.0, 0.0, 1.0 / 60.0, &[], &mut sh, false, &mut r);
        assert_eq!(h.mode(false), Mode::Stop(1.0));
    }

    #[test]
    fn one_racer_revs_a_curve_at_a_time() {
        let curves = [curve()];
        let mut sh = Shared::default();
        let mut lcg = Lcg::new(3);
        let mut r = || lcg.next01();
        let mut a = Hold::reset(&mut r);
        let mut b = Hold::reset(&mut r);
        let dt = 1.0 / 60.0;
        let mut seen = false;
        for i in 0..120 {
            let clock = -3.0 + i as f32 * dt;
            a.update(clock, 0.0, dt, &curves, &mut sh, false, &mut r);
            b.update(clock, 0.0, dt, &curves, &mut sh, false, &mut r);
            // The wiggle may hold either off; when both are free, at most one revs.
            assert!(!(0.0 < a.rev_left && 0.0 < b.rev_left));
            seen |= 0.0 < a.rev_left || 0.0 < b.rev_left;
        }
        assert!(seen);
    }
}

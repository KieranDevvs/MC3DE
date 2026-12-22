//! The bike rider (F-19 / V-09): the 0x1D0-byte object built by the player's and the AI's set-ups for a two-wheeler
//! (FUN_002E4AE0 / FUN_002E53E8, vtable 0x627A58; owner +0x20), its pose machine FUN_002E5BC0 (vt+0x10), reset
//! FUN_002E4CF0 (vt+0x0C), throw FUN_002EAE58 (vt+0x18) and contact handler FUN_002E9D98 (vt+0x1C); the draw is the
//! caller's (FUN_002E97A8, [`lod`]). port-checklist F-19 holds the traced notes.
//!
//! The rider's pose is built each frame from two clip sets in the bike's pack (`vp_<bike>_g.pck`, the table T at
//! pack root +0x4C, `mc3_assets::packclip`): the **request** clips T[0..17] (steer_stop, slow, med, fast, duck,
//! brake, wheelie, burnout, lookright ×2, steer_reverse, forward, right ×2, standup, _forward, _backward), each
//! sampled at the lean (+0x19C) rather than in time and cross-faded into the next request, and the **state** clips
//! T[17 + s] played in time over them (reverse, idle_sit, garage idles, reset, impacts, ejects, …).
//!
//! The rider's world matrix is the bike's (FUN_0059C6C0's sway blend, the tune's +0xC, is 0 in every bike pack, and
//! the `<bike>_driver` archetype it reads does not ship), so the caller places the pose at the bike's matrix; after a
//! throw, the crash ragdoll's body (`ragdoll.rs`, rider +0xC repointed by FUN_002EA4C0).

use glam::{Mat3, Vec3};
use mc3_assets::packclip::{self, Clip};

/// Request 4 (duck), the throw's upside-down request.
const DUCK: i16 = 4;

/// The handlebar turn per request (DAT_00616278, 17 floats; FUN_002EB110).
const HANDLEBAR: [f32; 17] = [0.43625, 0.43625, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.43625, 0.0, 0.0, 0.0, 0.5235, 0.5235, 0.5235];

/// Input controller +0x28 flags.
pub const WEIGHT_XFER: u32 = 0x1;
pub const LOOKBACK: u32 = 0x20;

/// The rider's input controller (FUN_00416B00's v +0: the driver controller's layout, controls.md §1 / §3).
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// +0x18 steer (game sign: + right).
    pub steer: f32,
    /// +0x20 stick Y, +0x24 stick X.
    pub stick_y: f32,
    pub stick_x: f32,
    /// +0x28 action flags ([`WEIGHT_XFER`], [`LOOKBACK`]).
    pub flags: u32,
}

/// What the rider reads of its bike (rider +0xA4 = the car sim B and its instance).
#[derive(Clone, Copy, Debug, Default)]
pub struct Bike {
    /// B +0x6C steer, +0x70 throttle, +0x74 brake, +0x78 handbrake, +0xB0 speed.
    pub steer: f32,
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub speed: f32,
    /// (B +0x14) +0x14 the gear (0 reverse), +0x1C the time since a shift.
    pub gear: i32,
    pub shift_timer: f32,
    /// B +0x150 the burnout, +0xCC the hold brake.
    pub burnout: f32,
    pub hold: f32,
    /// B +0x14C bit 0 (the `IAC` lock).
    pub iac_locked: bool,
    /// B vt+0x38: the airtime.
    pub airtime: f32,
    /// The body's velocity (instance +0x40) and the instance matrix's rows (x, y, z).
    pub velocity: Vec3,
    pub rows: Mat3,
    /// The bike arcade object's wobble phase (V +0x20) over its tune's WobbleFrequency (+0x9C); negative when idle.
    pub wobble: f32,
}

/// A rider's clips: the bike pack's sampled clips and its table T (58 entries, `packclip::read_table`).
#[cfg_attr(test, derive(Clone))]
pub struct Clips {
    pub clips: Vec<Clip>,
    pub table: Vec<Option<usize>>,
    /// The rider's streamed cloth clips (rider +0x184 / +0x188 / +0x18C: slow, med, fast; `packclip::read_cloth`),
    /// indices into `clips`; None until [`Clips::with_cloth`].
    pub cloth: [Option<usize>; 3],
}

impl Clips {
    pub fn read(pack: &[u8]) -> anyhow::Result<Clips> {
        let clips = packclip::read_all(pack)?;
        let table = packclip::read_table(pack, &clips);
        anyhow::ensure!(table.len() == packclip::REQUESTS + packclip::STATES, "no rider clip table");
        Ok(Clips { clips, table, cloth: [None; 3] })
    }

    /// FUN_002E91B0: the rider record's three cloth stream records, once the model has streamed in.
    pub fn with_cloth(mut self, cloth: [Clip; 3]) -> Clips {
        for (k, c) in cloth.into_iter().enumerate() {
            self.cloth[k] = Some(self.clips.len());
            self.clips.push(c);
        }
        self
    }

    /// FUN_002E5B90: T[+4 + 4r].
    fn request(&self, r: i16) -> Option<&Clip> {
        (0..packclip::REQUESTS as i16).contains(&r).then(|| self.table[r as usize]).flatten().map(|i| &self.clips[i])
    }

    /// FUN_002E5BA8: T[+0x48 + 4s].
    fn state(&self, s: i16) -> Option<usize> {
        (0..packclip::STATES as i16).contains(&s).then(|| self.table[packclip::REQUESTS + s as usize]).flatten()
    }
}

/// A clip channel buffer (FUN_00459070: its count is the largest clip's; the values are not cleared).
type Buf = Vec<f32>;

fn lerp_into(t: f32, out: &mut [f32], a: &[f32], b: &[f32]) {
    for ((o, a), b) in out.iter_mut().zip(a).zip(b) {
        *o = a + (b - a) * t;
    }
}

pub struct Rider {
    pub clips: Clips,
    /// Each bone's mirror partner (bone +0x3C; −1 none) in bone order; the root has six channels, the others three.
    mirror: Vec<i32>,
    /// +0xB4 the request, +0xB6 the pending one (−1 none).
    pub request: i16,
    pub pending: i16,
    /// +0xBA the state (−1 none), +0xC0 its clip (an index into `clips.clips`), +0xC4 frame, +0xC6 sub-frame, +0xC8
    /// mode (0 once, 1 hold the last frame, 2 loop, 3 backwards).
    pub state: i16,
    clip: Option<usize>,
    frame: i32,
    sub: f32,
    mode: i32,
    /// +0x198 the idle timer, +0x19C the lean [−1, 1], +0x1A0 its rate, +0x1A4 the cross-fade, +0x1A8 its rate.
    pub idle: f32,
    pub lean: f32,
    lean_rate: f32,
    fade: f32,
    fade_rate: f32,
    /// +0x1C4: thrown (the throw sets it, the reset clears it).
    pub thrown: bool,
    /// The pose's channels this frame (the update's buffer).
    pub channels: Buf,
    /// +0x120 the ragdoll type (FUN_002E5898; None when its files did not load), +0x11C the instance.
    pub ragdoll_type: Option<std::sync::Arc<crate::ragdoll::Type>>,
    pub ragdoll: Option<crate::ragdoll::Ragdoll>,
    /// FUN_002EA4C0 asked for this frame: the playing eject clip's [`crate::ragdoll::launch`]; the owner starts the
    /// instance with the world right after the update.
    pub launch: Option<Vec3>,
    /// Instances the reset dropped (FUN_002EADE0), for the owner to take out of the world.
    pub dropped: Vec<crate::ragdoll::Ragdoll>,
    /// How many resets have run: the novelty head's melt clock (+0x180, zeroed by the reset) lives with its draw.
    pub resets: u32,
}

impl Rider {
    /// FUN_002E4AE0 / FUN_002E53E8 for a model whose skeleton pairs bones by `mirror`, then the reset.
    pub fn new(clips: Clips, mirror: Vec<i32>) -> Rider {
        let n = 3 + 3 * mirror.len();
        let mut r = Rider {
            clips,
            mirror,
            request: 0,
            pending: -1,
            state: -1,
            clip: None,
            frame: 0,
            sub: 0.0,
            mode: 0,
            idle: 0.0,
            lean: 0.0,
            lean_rate: 5.0,
            fade: 0.0,
            fade_rate: 0.0,
            thrown: false,
            channels: vec![0.0; n],
            ragdoll_type: None,
            ragdoll: None,
            launch: None,
            dropped: Vec::new(),
            resets: 0,
        };
        r.reset();
        r
    }

    /// FUN_002E4CF0 (vt+0x0C): states and timers cleared, the ragdoll dropped (FUN_002EADE0, [`Self::dropped`]),
    /// request 0 with no pending one, the lean rate 5, then the `reset` state clip (T state 6) once when the pack has
    /// one.
    pub fn reset(&mut self) {
        self.resets = self.resets.wrapping_add(1);
        self.dropped.extend(self.ragdoll.take());
        self.launch = None;
        self.frame = 0;
        self.sub = 0.0;
        self.mode = 0;
        self.fade_rate = 0.0;
        self.thrown = false;
        self.set_state(-1, 0);
        self.idle = 0.0;
        self.pending = -1;
        self.lean_rate = 5.0;
        self.request = 0;
        self.lean = 0.0;
        self.fade = 0.0;
        if self.clips.state(6).is_some() {
            self.set_state(6, 0);
        }
    }

    /// FUN_002E5AC8: the state and its clip. States 0x12..0x14 play the rider's streamed cloth blocks (rider
    /// +0x184..+0x18C: the block's clip at +0x20, FUN_003B29A8 checking it has streamed in); a placeholder block's
    /// clip has no frames, so its state ends in the same update (the frame step's last frame is −1).
    fn set_state(&mut self, state: i16, mode: i32) {
        self.state = state;
        let clip = match state {
            -1 => None,
            0x12..=0x14 => self.clips.cloth[(state - 0x12) as usize],
            _ => self.clips.state(state),
        };
        // FUN_002E5A98: frame 0 (the last frame backwards), the mode, sub-frame 0; no clip → mode 0.
        self.clip = clip;
        self.mode = if clip.is_some() { mode } else { 0 };
        self.frame = match clip {
            Some(c) if mode == 3 => self.clips.clips[c].frames as i32 - 1,
            _ => 0,
        };
        self.sub = 0.0;
    }

    fn last_frame(&self) -> Option<i32> {
        self.clip.map(|c| self.clips.clips[c].frames as i32 - 1)
    }

    /// FUN_002EAE58 (vt+0x18): thrown off, with the contact impulse `dir` (y raised to 0; None from the tip-over).
    /// Upside down (up y < −0.1) the next request is 4 (duck, fade 6); otherwise an eject state: by the bike's
    /// pitch / roll without `dir`, else by `dir` against the bike's z (> 0.8: over or front by the simulation stream
    /// DAT_006D5550 % 3; < −0.45: back, played once) and x (right / left). No-op while a ragdoll exists.
    pub fn throw(&mut self, rows: Mat3, dir: Option<Vec3>, rand: &mut crate::engine_sound::Lcg) {
        if self.ragdoll.is_some() {
            return;
        }
        let (x, up, z) = (rows.x_axis, rows.y_axis, rows.z_axis);
        if up.y < -0.1 {
            self.pending = DUCK;
            self.fade_rate = 6.0;
            return;
        }
        let (state, mode) = match dir {
            None => {
                let s = if 0.79 < z.y {
                    0xD
                } else if z.y < -0.79 {
                    0xF
                } else if 0.79 < x.y {
                    0x10
                } else if x.y < -0.79 {
                    0x11
                } else {
                    0xF
                };
                (s, 1)
            }
            Some(d) => {
                let len = d.length();
                let along = if 0.0 < len * len { d.dot(z) / len } else { 0.0 };
                if 0.8 < along {
                    (if rand.next() % 3 == 0 { 0xD } else { 0xE }, 1)
                } else if along < -0.45 {
                    (0xF, 0)
                } else if 0.0 < d.dot(x) {
                    (0x10, 1)
                } else {
                    (0x11, 1)
                }
            }
        };
        self.set_state(state, mode);
        self.thrown = true;
    }

    /// FUN_002E9D98 (vt+0x1C) without a ragdoll, called by the owner's contact callback FUN_002C5308 while the bike
    /// has no car mode (car vt+0x34): with no state clip playing, the bike at 5 m/s or more and not upside down
    /// (up y ≥ −0.1), a summed contact impulse `j` of 50 or more counts; above 700 it starts an impact request: more
    /// than 560 along the bike's z → 11 (fade 6), else by its side part s = j · x: > 70 → 13, < −70 → 12, else 1 (fade
    /// 4), unless one of 11..13 (or 1 for the last) is already pending. Against a movable prop (`prop`: the other
    /// archetype's type flags & 2) the impact state: |s| > 350 → 0xC, s > 70 → 10, s < −70 → 0xB (played once).
    pub fn contact(&mut self, j: Vec3, rows: Mat3, speed: f32, prop: bool) {
        if self.clip.is_some() {
            return;
        }
        let f = j.length();
        if f < 50.0 || speed < 5.0 || rows.y_axis.y < -0.1 {
            return;
        }
        let side = j.dot(rows.x_axis);
        let busy = |p: i16| p == 0xB || p == 0xD || p == 0xC;
        if f <= 700.0 {
            // Below 700 only the prop states.
        } else if 560.0 < j.dot(rows.z_axis) {
            if !(self.request == 0xB || busy(self.pending)) {
                self.pending = 0xB;
                self.fade_rate = 6.0;
            }
        } else {
            let next = if 70.0 < side {
                Some(0xD)
            } else if side < -70.0 {
                Some(0xC)
            } else if self.pending == 1 {
                None
            } else {
                Some(1)
            };
            if let Some(n) = next.filter(|_| !busy(self.pending)) {
                self.pending = n;
                self.fade_rate = 4.0;
            }
        }
        if !prop {
            return;
        }
        if 350.0 < side.abs() {
            self.set_state(0xC, 0);
        } else if 70.0 < side {
            self.set_state(10, 0);
        } else if side < -70.0 {
            self.set_state(0xB, 0);
        }
    }

    /// FUN_002EB110: the handlebar turn, the lean clamped to ±0.5 × the request's DAT_00616278 entry (cross-faded
    /// toward the pending one's), for the bike's handlebar bone M+0x2DAC (`car_bones::Bones::update`).
        pub fn handlebar(&self) -> f32 {
        let k = |r: i16| HANDLEBAR.get(r as usize).copied().unwrap_or(0.0);
        let f = if self.pending == -1 { k(self.request) } else { k(self.request) + (self.fade * k(self.pending) - k(self.request)) * self.fade };
        self.lean.clamp(-0.5, 0.5) * f
    }

    /// FUN_00458908 on the rider's skeleton: each bone paired with a later one swaps its channels with it, and every
    /// bone negates its x translation (the root, flag 0x80) and its y and z rotations (flags 4 / 8).
    fn mirror(&self, buf: &mut [f32]) {
        let base = |i: usize| if i == 0 { 0 } else { 3 + 3 * i };
        for (i, &p) in self.mirror.iter().enumerate() {
            let at = base(i);
            let n = if i == 0 { 6 } else { 3 };
            if at + n > buf.len() {
                break;
            }
            if p != -1 && (p as usize) > i {
                let off = 3 * (p as usize - i);
                for c in at..at + n {
                    if c + off < buf.len() {
                        buf.swap(c, c + off);
                    }
                }
            }
            if i == 0 {
                buf[0] = -buf[0];
            }
            buf[at + n - 2] = -buf[at + n - 2];
            buf[at + n - 1] = -buf[at + n - 1];
        }
    }

    /// FUN_002E90A8(a, b): mirror a request pose for the lean's sign.
    fn mirror_request(&self, buf: &mut [f32], a: i16, b: i16) {
        let paired = |r: i16| matches!(r, 8 | 9 | 0xC | 0xD | 10);
        let left = self.lean < 0.0 && (a == 9 || !(paired(a) || paired(b)));
        if left || a == 9 || a == 0xD {
            self.mirror(buf);
        }
    }

    /// The sample position of request `r` at the lean: (lean + 1) / 2 for the two-sided requests, else |lean|.
    fn request_x(&self, r: i16) -> f32 {
        if matches!(r, 8 | 9 | 0xD | 0xC | 10) { (self.lean + 1.0) * 0.5 } else { self.lean.abs() }
    }

    /// FUN_002E5BC0's request machine: when no request is pending the jump table at 0x649E70 (decompile notes in
    /// F-19) picks the next one and its fade, and sets the lean rate; otherwise the cross-fade runs.
    fn requests(&mut self, input: &Input, b: &Bike, f20: f32, up_y: f32, dt: f32) {
        if self.pending != -1 || 0x11 <= self.request as i32 {
            self.fade = if 0.0 < self.fade_rate { self.fade + self.fade_rate * dt } else { 1.0 };
            if 1.0 <= self.fade {
                self.request = self.pending;
                self.pending = -1;
                self.fade = 0.0;
            }
            return;
        }
        let (s1, f22, f23, f24) = (input.flags, input.stick_y, input.stick_x, input.steer);
        let v = b.airtime;
        let lean_btn = s1 & WEIGHT_XFER != 0;
        let look = s1 & LOOKBACK != 0;
        let mut next: Option<(i16, f32)> = None;
        let burnout = 0.0 < b.burnout && 0.1 < b.throttle && 0.0 < b.handbrake && b.gear != 0;
        let look_pick = |f24: f32| if 0.1 < f24 { 8 } else { 9 };
        // Case 2's weight-transfer block (cases 2, 8 / 9).
        let lean_block = |next: &mut Option<(i16, f32)>| {
            if next.is_some() || !lean_btn {
                return;
            }
            *next = if !b.iac_locked && 0.25 < v && f22 < -0.5 {
                Some((15, 2.0))
            } else if !b.iac_locked && 0.25 < v && 0.5 < f22 {
                Some((16, 2.0))
            } else if 0.0 < b.throttle && f23.abs() <= 0.5 && f22 < -0.5 && 20.0 < f20 {
                Some((4, 2.0))
            } else if 0.0 < b.throttle && f23.abs() <= 0.5 && 0.5 < f22 {
                Some((6, 3.0))
            } else if 0.0 < b.brake && f23.abs() <= 0.5 && f22 < 0.5 {
                Some((5, 5.0))
            } else {
                None
            };
        };
        let standup_leans = |next: &mut Option<(i16, f32)>, fade: f32| {
            if lean_btn && !b.iac_locked && 0.25 < v {
                if f22 < -0.5 {
                    *next = Some((15, fade));
                } else if 0.5 < f22 {
                    *next = Some((16, fade));
                }
            }
        };
        let rate = match self.request {
            0 | 1 => {
                if self.request == 0 {
                    next = if f20 < -1.0 {
                        Some((10, 3.0))
                    } else if burnout {
                        Some((7, 2.0))
                    } else if 2.0 < f20 {
                        Some((1, 2.0))
                    } else {
                        None
                    };
                } else {
                    next = if burnout {
                        Some((7, 3.0))
                    } else if 5.0 < f20 {
                        Some((2, 2.0))
                    } else if f20 <= 1.0 {
                        Some((0, 3.0))
                    } else if look {
                        Some((look_pick(f24), 3.0))
                    } else {
                        None
                    };
                }
                5.0
            }
            2 => {
                lean_block(&mut next);
                if next.is_none() {
                    next = if 0.25 < v {
                        Some((14, 2.0))
                    } else if 20.0 < f20 && 0.0 < b.throttle && b.brake == 0.0 {
                        Some((3, 2.0))
                    } else if f20 <= 5.0 {
                        Some((1, 2.0))
                    } else if look {
                        Some((look_pick(f24), 4.0))
                    } else {
                        None
                    };
                }
                2.5
            }
            3 => {
                if lean_btn {
                    standup_leans(&mut next, 2.0);
                    if next.is_none() {
                        next = if 0.0 < b.brake && f23.abs() <= 0.5 && f22 < 0.5 {
                            Some((5, 5.0))
                        } else if 0.0 < b.throttle && f23.abs() <= 0.5 && 0.5 < f22 {
                            Some((6, 3.0))
                        } else if 0.0 < b.throttle && f23.abs() <= 0.5 && f22 < -0.5 && 20.0 < f20 {
                            Some((4, 3.0))
                        } else {
                            None
                        };
                    }
                }
                if next.is_none() {
                    next = if 0.25 < v {
                        Some((14, 2.0))
                    } else if b.throttle == 0.0 && 0.0 < b.brake {
                        Some((2, 0.0))
                    } else if f20 <= 15.0 {
                        Some((2, 2.0))
                    } else {
                        None
                    };
                }
                2.5
            }
            4 => {
                if 0.5 <= up_y {
                    if s1 & 0x21 == 0x20 {
                        next = Some((look_pick(f24), 4.0));
                    } else {
                        standup_leans(&mut next, 2.0);
                        if next.is_none() {
                            next = if 0.25 < v {
                                Some((14, 2.0))
                            } else if !(lean_btn && f22 <= -0.5 && 20.0 < f20) {
                                Some((3, 2.0))
                            } else {
                                None
                            };
                        }
                    }
                }
                2.0
            }
            5 => {
                next = if f20 < 1.0 {
                    Some((0, 3.0))
                } else if b.brake == 0.0 {
                    Some((if f20 <= 15.0 { 1 } else { 2 }, 3.0))
                } else {
                    None
                };
                2.0
            }
            6 => {
                if !(lean_btn && f23.abs() <= 0.99 && -0.5 <= f22 && b.throttle != 0.0) {
                    next = Some((2, 3.0));
                }
                2.0
            }
            7 => {
                if b.handbrake <= 0.0 || b.burnout <= 0.0 || b.gear == 0 || 0.0 < b.hold {
                    next = Some(if f20 < 1.0 { (0, 5.0) } else { (2, 2.0) });
                }
                2.0
            }
            8 | 9 => {
                if look {
                    next = if self.request == 9 && 0.45 < self.lean {
                        Some((8, 3.0))
                    } else if self.request == 8 && self.lean < -0.45 {
                        Some((9, 3.0))
                    } else if b.gear == 0 && f20 < -1.0 {
                        Some((10, 3.0))
                    } else if burnout {
                        Some((7, 2.0))
                    } else {
                        None
                    };
                    lean_block(&mut next);
                    if next.is_none() {
                        next = if 0.25 < v {
                            Some((14, 2.0))
                        } else if 20.0 < f20 && 0.0 < b.throttle && b.brake == 0.0 {
                            Some((3, 2.0))
                        } else if f20 <= 5.0 {
                            Some((1, 2.0))
                        } else {
                            None
                        };
                    }
                } else {
                    next = Some(if 20.0 < f20 && 0.0 < b.throttle && b.brake == 0.0 { (3, 5.0) } else { (if f20 <= 5.0 { 1 } else { 2 }, 5.0) });
                }
                2.5
            }
            10 => {
                if b.gear != 0 {
                    next = Some((0, 3.0));
                }
                5.0
            }
            11..=13 => {
                next = Some(if 20.0 < f20 && 0.0 < b.throttle && b.brake == 0.0 { (3, 2.0) } else { (if 5.0 < f20 { 2 } else { 1 }, 2.0) });
                2.5
            }
            14 => {
                if v <= 0.0 {
                    next = Some((if 5.0 < f20 { 4 } else { 1 }, 5.0));
                } else {
                    standup_leans(&mut next, 1.0);
                }
                2.5
            }
            _ => {
                // 15 / 16.
                if !lean_btn || v <= 0.0 {
                    next = Some(if 20.0 < f20 && 0.0 < b.throttle && b.brake == 0.0 { (4, 5.0) } else { (if 5.0 < f20 { 2 } else { 1 }, 5.0) });
                } else {
                    standup_leans(&mut next, 1.0);
                }
                2.5
            }
        };
        if let Some((r, fade)) = next {
            self.pending = r;
            self.fade_rate = fade;
        }
        self.lean_rate = rate;
    }

    /// FUN_002E5BC0 (vt+0x10), the rider's update without a ragdoll, on the game step `dt` (the clips at
    /// [`CLIP_RATE`]) and `garage` (DAT_00619B00 = 5, which holds the lean at 0). Leaves the pose in [`Self::channels`].
    pub fn update(&mut self, input: &Input, b: &Bike, up_y: f32, dt: f32, garage: bool) {
        if self.ragdoll.is_some() {
            self.update_ragdoll(dt);
            return;
        }
        let f42 = -b.velocity.dot(b.rows.z_axis);
        // The idle timer: request 0, no steer, no throttle and below 4.47 m/s.
        if self.request == 0 && b.steer == 0.0 && b.throttle == 0.0 && b.speed < 4.47 {
            self.idle += dt;
        } else {
            self.idle = 0.0;
        }
        self.ambient(b, f42);
        self.requests(input, b, f42, up_y, dt);
        // The lean's target: half the steer, or the stick X's when moving and off centre, less the brake wobble.
        let mut target = 0.0;
        if !garage {
            target = input.steer * 0.5;
            if 2.0 < f42 && input.stick_x != 0.0 {
                target = input.stick_x.signum() * 0.5 + input.stick_x * 0.5;
            }
            if 0.0 <= b.wobble {
                target = (target - (b.wobble - 0.5) * 0.5).clamp(-1.0, 1.0);
            }
        }
        if self.lean < target {
            self.lean = (self.lean + self.lean_rate * dt).min(target);
        } else if target < self.lean {
            self.lean = (self.lean - self.lean_rate * dt).max(target);
        }
        self.lean = self.lean.clamp(-1.0, 1.0);
        self.pose_requests();
        self.pose_state();
        // At the last frame of an eject state 0xD..0x11, FUN_002EA4C0 starts the crash ragdoll (with a type and no
        // instance yet) and the eject's fly state 0x15..0x19 follows, held at its last frame.
        if let (Some(c), Some(last)) = (self.clip, self.last_frame())
            && (0xD..=0x11).contains(&self.state)
            && last <= self.frame
            && self.ragdoll_type.is_some()
            && self.launch.is_none()
        {
            self.launch = Some(crate::ragdoll::launch(&self.clips.clips[c], garage));
            self.set_state(self.state + 8, 1);
        }
        self.advance(dt);
    }

    /// FUN_002E5BC0's ragdoll branch after the body's upright step ([`crate::ragdoll::Ragdoll::upright`], the
    /// owner's): a fly state 0x15..0x19 at its last frame loops its `rider_loop` state 0x24..0x28 (mode 2); the
    /// state clip alone is sampled into a fresh buffer (no request pose; between frames by the sub-frame), mirrored
    /// for 0x19 / 0x28 (FUN_002E9150) and posed without the root's position (FUN_00458C88(…, 0): the skeleton's root
    /// stays at the holder), then the frame step. The tumble states 0x1A..0x1E need the root freed, which only the
    /// contact handler's ragdoll branch does (not reached, ragdoll.rs).
    fn update_ragdoll(&mut self, dt: f32) {
        if let (Some(_), Some(last)) = (self.clip, self.last_frame())
            && (0x15..=0x19).contains(&self.state)
            && self.frame == last
        {
            self.set_state(self.state + 0xF, 2);
        }
        let Some(ci) = self.clip else { return };
        let clip = &self.clips.clips[ci];
        let last = clip.frames as i32 - 1;
        let mut v = vec![0.0; self.channels.len()];
        let frame = self.frame.max(0) as usize;
        if self.frame == last || self.sub == 0.0 {
            clip.sample_into(frame, &mut v);
        } else {
            let (mut a, mut b) = (vec![0.0; v.len()], vec![0.0; v.len()]);
            clip.sample_into(frame, &mut a);
            clip.sample_into(frame + 1, &mut b);
            lerp_into(self.sub, &mut v, &a, &b);
        }
        if matches!(self.state, 4 | 10 | 0x19 | 0x28 | 0x1E | 0x23) {
            self.mirror(&mut v);
        }
        v[..3].fill(0.0);
        self.channels = v;
        self.advance(dt);
    }

    /// The ambient states (no request clip involved): the stop pose, the garage idles after 10 s, the shift / brake /
    /// handbrake states (slots 7..9, empty in every pack), the cloth by speed and idle_sit.
    fn ambient(&mut self, b: &Bike, f42: f32) {
        let stop_wanted = b.gear == 0 && b.handbrake == 0.0 && (self.request == 10 || self.pending == 10);
        let Some(last) = self.last_frame() else {
            if stop_wanted {
                self.set_state(0, 2);
            } else if 10.0 < self.idle {
                let s = (crate::sound::GameRand::shared().next() % 4) as i16 + 2;
                self.set_state(s, 0);
                self.idle = 0.0;
            } else if b.shift_timer < 0.1 && self.clips.state(7).is_some() {
                self.set_state(7, 0);
            } else if 0.0 < b.brake && self.clips.state(8).is_some() {
                self.set_state(8, 1);
            } else if 0.0 < b.handbrake && self.clips.state(9).is_some() {
                self.set_state(9, 1);
            } else if self.idle == 0.0 {
                if 44.7 < f42 {
                    self.set_state(0x14, 0);
                } else if 22.35 < f42 {
                    self.set_state(0x13, 0);
                } else if 4.47 < f42 {
                    self.set_state(0x12, 0);
                }
            } else if self.request == 0 && 0.0 < self.idle {
                self.set_state(1, 0);
            }
            return;
        };
        let stop_branch = |r: &mut Rider| {
            if b.gear == 0 && b.handbrake <= 0.0 {
                if r.frame as i32 == last {
                    r.set_state(0, 0);
                }
            } else {
                r.set_state(-1, 0);
            }
        };
        if self.state == 0 {
            stop_branch(self);
        } else if !stop_wanted {
            match self.state {
                8 if b.brake == 0.0 => self.set_state(-1, 0),
                9 if b.handbrake == 0.0 => self.set_state(-1, 0),
                1..=5 if 0.0 < b.throttle || 0.0 < b.steer.abs() => self.set_state(-1, 0),
                _ => {}
            }
        } else {
            self.set_state(0, 0);
        }
    }

    /// The request pose: the current and pending request clips sampled at the lean (between frames when it falls
    /// between them), each mirrored for the lean's sign, cross-faded by +0x1A4; at a clip's last frame the two are
    /// faded first and mirrored together.
    fn pose_requests(&mut self) {
        let Some(c) = self.clips.request(self.request) else { return };
        let p = if self.pending != -1 { self.clips.request(self.pending) } else { None };
        let n = self.channels.len();
        let at = |clip: &Clip, x: f32| -> (usize, f32) {
            let last = clip.frames.saturating_sub(1);
            let fa = x * last as f32;
            ((fa as i32).clamp(0, last as i32) as usize, fa - (fa as i32).clamp(0, last as i32) as f32)
        };
        let sample = |clip: &Clip, x: f32| -> Buf {
            let (i, frac) = at(clip, x);
            let mut out = vec![0.0; n];
            if frac < 0.01 {
                clip.sample_into(i, &mut out);
            } else if 0.99 < frac {
                clip.sample_into(i + 1, &mut out);
            } else {
                let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
                clip.sample_into(i, &mut a);
                clip.sample_into(i + 1, &mut b);
                lerp_into(frac, &mut out, &a, &b);
            }
            out
        };
        let (ia, _) = at(c, self.request_x(self.request));
        if ia + 1 < c.frames {
            let mut a = sample(c, self.request_x(self.request));
            self.mirror_request(&mut a, self.request, -1);
            match p {
                None => self.channels.copy_from_slice(&a),
                Some(p) => {
                    let mut bp = sample(p, self.request_x(self.pending));
                    self.mirror_request(&mut bp, self.pending, -1);
                    if self.fade < 0.01 {
                        self.channels.copy_from_slice(&a);
                    } else if 0.99 < self.fade {
                        self.channels.copy_from_slice(&bp);
                    } else {
                        let mut out = vec![0.0; n];
                        lerp_into(self.fade, &mut out, &a, &bp);
                        self.channels = out;
                    }
                }
            }
        } else {
            let mut buf = std::mem::take(&mut self.channels);
            match p {
                None => c.sample_into(ia, &mut buf),
                Some(p) => {
                    let (ib, _) = at(p, self.request_x(self.pending));
                    if self.fade < 0.01 {
                        c.sample_into(ia, &mut buf);
                    } else if self.fade <= 0.99 {
                        let (mut a, mut bb) = (vec![0.0; n], vec![0.0; n]);
                        c.sample_into(ia, &mut a);
                        p.sample_into(ib, &mut bb);
                        lerp_into(self.fade, &mut buf, &a, &bb);
                    } else {
                        p.sample_into(ib, &mut buf);
                    }
                }
            }
            self.mirror_request(&mut buf, self.request, self.pending);
            self.channels = buf;
        }
    }

    /// The state clip over the request pose: the garage idles (2..5) replace it, the others overlay their channel
    /// triplets that move (any |v| > 0.001, FUN_00458B80); between clip frames the two are interpolated by the
    /// sub-frame. States 4, 10, 0x19, 0x28, 0x1E and 0x23 are mirrored whole (FUN_002E9150).
    fn pose_state(&mut self) {
        let Some(ci) = self.clip else { return };
        let clip = &self.clips.clips[ci];
        let last = clip.frames as i32 - 1;
        if last < self.frame {
            return;
        }
        let n = self.channels.len();
        let frame = self.frame.max(0) as usize;
        let mut v = vec![0.0; n];
        if self.frame == last || self.sub == 0.0 {
            if (2..=5).contains(&self.state) {
                clip.sample_into(frame, &mut self.channels);
            } else {
                clip.sample_into(frame, &mut v);
                overlay(&mut self.channels, &v, clip.channels);
            }
        } else {
            let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
            clip.sample_into(frame, &mut a);
            clip.sample_into(frame + 1, &mut b);
            let t = self.sub;
            if (2..=5).contains(&self.state) {
                lerp_into(t, &mut self.channels, &a, &b);
            } else {
                lerp_into(t, &mut v, &a, &b);
                overlay(&mut self.channels, &v, clip.channels);
            }
        }
        if matches!(self.state, 4 | 10 | 0x19 | 0x28 | 0x1E | 0x23) {
            let mut buf = std::mem::take(&mut self.channels);
            self.mirror(&mut buf);
            self.channels = buf;
        }
    }

    /// The clip's frame step at [`CLIP_RATE`]; at the end mode 0 clears the state, mode 1 holds the last frame and
    /// mode 2 loops. (Mode 3, backwards, is never asked for.)
    fn advance(&mut self, dt: f32) {
        let Some(last) = self.last_frame() else { return };
        self.sub += dt * CLIP_RATE;
        // Whole steps however the frame times add up.
        while 1.0 - 1e-4 <= self.sub {
            self.sub = (self.sub - 1.0).max(0.0);
            self.frame += 1;
        }
        if last <= self.frame {
            match self.mode {
                1 => {
                    self.frame = last;
                    self.sub = 0.0;
                }
                0 => self.set_state(-1, 0),
                2 => self.frame = 0,
                _ => {}
            }
        }
    }
}

/// FUN_00458B80(0.001): copies each channel triplet of `v` (over the clip's own channels, FUN_004591D0) where any
/// of the three is above the threshold.
fn overlay(out: &mut [f32], v: &[f32], channels: usize) {
    let n = (out.len().min(channels) as f32 / 3.0) as usize;
    for t in 0..n {
        let s = &v[3 * t..3 * t + 3];
        if s.iter().any(|x| 0.001 < x.abs()) {
            out[3 * t..3 * t + 3].copy_from_slice(s);
        }
    }
}

/// The novelty heads (G-12 `getheadj..m`, DAT_00619D68 = 0..3: happy face, pumpkin, bunny ears, snowman), drawn by
/// FUN_002E97A8 after the body: `shared_tex.ppf` slot 17 + index at the copy of the `head` bone's matrix (+0xE0).
pub const HEADS: u8 = 4;
/// The snowman, whose draw melts it (FUN_002F4410).
pub const SNOWMAN: u8 = 3;

/// DAT_00649EB4 by head index, read by FUN_002E9060: whether the head hides the rider's own (all but the bunny ears).
pub const HEAD_HIDES: [bool; 5] = [true, true, false, true, true];

/// The end of the pose update FUN_002E5BC0 (0x2E8D3C..0x2E9004) when the head hides the rider's own: the `head` bone's
/// matrix scaled by 0 (FUN_002408F8), then each child (bone +0x18, siblings +0x14) and each child's child scaled by 0
/// with its translation set to the head's. Deeper bones are left alone.
pub fn hide_head(pose: &mut [glam::Mat4], parents: &[i32], head: usize) {
    let Some(at) = pose.get(head).map(|m| m.w_axis) else { return };
    let collapsed = glam::Mat4::from_cols(glam::Vec4::ZERO, glam::Vec4::ZERO, glam::Vec4::ZERO, at);
    let child = |p: usize| parents.iter().enumerate().filter(move |&(_, &q)| q == p as i32).map(|(i, _)| i);
    pose[head] = collapsed;
    let children: Vec<usize> = child(head).collect();
    for &c in &children {
        pose[c] = collapsed;
        for g in child(c).collect::<Vec<_>>() {
            pose[g] = collapsed;
        }
    }
}

/// The snowman's melt (0x2E9CAC..0x2E9CE0, each draw): +0x180 += the frame time DAT_00618E20, and the draw's morph
/// table (FUN_002F4410, VU mem 792..807) is (0, 0, 1, t / 255) in every entry, t = clamp(+0x180 / 60, 0, 1): each vertex
/// moves by (its +128 vector − 127.5) · t / 255, the whole melt taking a minute of drawn frames from the rider's reset.
pub const MELT_SECONDS: f32 = 60.0;

pub fn melt(time: f32) -> f32 {
    (time / MELT_SECONDS).clamp(0.0, 1.0)
}

/// FUN_002E9638: the rider's LOD by the distance to the camera (× 0.333 in the Instant Replay, app state
/// DAT_00619958 +4 = 3): below 15 m 0,
/// 35 m 1, 50 m 2, else 4; the draw FUN_002E97A8 skips LOD 3 and above.
pub fn lod(distance: f32, replay: bool) -> u32 {
    let distance = if replay { distance * 0.333 } else { distance };
    if distance < 15.0 {
        0
    } else if distance < 35.0 {
        1
    } else if distance < 50.0 {
        2
    } else {
        4
    }
}

/// The clips' frames per second of game time. The game steps a clip by updates: one clip frame every DAT_00616258 of
/// them, 1 in a race (two 50 Hz vblanks an update), 2 in the garage (step mode DAT_0061C31C = 1, one vblank) and
/// round(1 / warp) under a slow motion (DAT_00618E50 below 1), so a clip frame is always 40 ms of game time. The port's
/// frame rate varies, so it counts the time.
pub const CLIP_RATE: f32 = 25.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn ducati() -> Option<Clips> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/vehicle/vp_ducati_999r_04/vp_ducati_999r_04_g.pck");
        Clips::read(&mc3_assets::fs::read(path).ok()?).ok()
    }

    fn partners() -> Vec<i32> {
        // The rider skeleton's pairs: 9..15 ↔ 16..22, 23 ↔ 24, 26..29 ↔ 30..33.
        let mut m = vec![-1; 34];
        for i in 0..7 {
            m[9 + i] = 16 + i as i32;
            m[16 + i] = 9 + i as i32;
        }
        m[23] = 24;
        m[24] = 23;
        for i in 0..4 {
            m[26 + i] = 30 + i as i32;
            m[30 + i] = 26 + i as i32;
        }
        m
    }

    #[test]
    fn mirroring_twice_is_the_identity_and_swaps_pairs() {
        let Some(clips) = ducati() else { return };
        let r = Rider::new(clips, partners());
        let v: Vec<f32> = (0..105).map(|i| i as f32).collect();
        let mut m = v.clone();
        r.mirror(&mut m);
        // Root: x translation and y / z rotations negated.
        assert_eq!(&m[..6], &[-0.0, 1.0, 2.0, 3.0, -4.0, -5.0]);
        // Bone 9 takes bone 16's channels with y / z negated.
        assert_eq!(&m[30..33], &[51.0, -52.0, -53.0]);
        assert_eq!(&m[51..54], &[30.0, -31.0, -32.0]);
        r.mirror(&mut m);
        assert_eq!(m, v);
    }

    #[test]
    fn a_standing_bike_settles_into_the_stop_request_then_rides_off() {
        let Some(clips) = ducati() else { return };
        let mut r = Rider::new(clips, partners());
        // The reset plays the `reset` state once.
        assert_eq!(r.state, 6);
        let rows = Mat3::IDENTITY;
        let mut b = Bike { gear: 2, rows, wobble: -1.0, ..Default::default() };
        let input = Input::default();
        for _ in 0..40 {
            r.update(&input, &b, 1.0, 1.0 / 25.0, false);
        }
        // The reset clip ran out; idle_sit plays while the timer runs.
        assert_eq!((r.request, r.pending), (0, -1));
        assert_eq!(r.state, 1);
        // Moving forward at 10 m/s (−z is forward): request 1 (slow) fades in over half a second, then 2 above 5 m/s.
        b.velocity = Vec3::new(0.0, 0.0, -10.0);
        b.speed = 10.0;
        b.throttle = 1.0;
        r.update(&input, &b, 1.0, 1.0 / 25.0, false);
        assert_eq!((r.request, r.pending), (0, 1));
        for _ in 0..13 {
            r.update(&input, &b, 1.0, 1.0 / 25.0, false);
        }
        assert_eq!(r.request, 1);
        for _ in 0..14 {
            r.update(&input, &b, 1.0, 1.0 / 25.0, false);
        }
        assert_eq!(r.request, 2);
        assert!(r.channels.iter().all(|v| v.is_finite()));
        // Steering right leans toward 0.5 at the rate 2.5 / s.
        let right = Input { steer: 1.0, ..Default::default() };
        r.update(&right, &b, 1.0, 0.1, false);
        assert!((r.lean - 0.25).abs() < 1e-5, "{}", r.lean);
        // Request 2 (med) turns no handlebar.
        assert_eq!(r.handlebar(), 0.0);
    }

    #[test]
    fn riding_plays_the_cloth_clip_by_speed() {
        let Some(clips) = ducati() else { return };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/vehicle");
        let (Ok(decal), Ok(ppf)) = (mc3_assets::fs::read(dir.join("decal.pck")), mc3_assets::fs::read(dir.join("rider.ppf"))) else { return };
        let cloth = |record| packclip::read_cloth(&decal, &ppf, record).unwrap();
        let mut r = Rider::new(clips.with_cloth(cloth(0)), partners());
        let mut b = Bike { gear: 2, rows: Mat3::IDENTITY, wobble: -1.0, velocity: Vec3::new(0.0, 0.0, -30.0), speed: 30.0, throttle: 1.0, ..Default::default() };
        let input = Input::default();
        for _ in 0..40 {
            r.update(&input, &b, 1.0, 1.0 / 25.0, false);
        }
        // 22.35 < 30 m/s ≤ 44.7: the med cloth (10 frames), played once and picked again.
        assert_eq!(r.state, 0x13);
        assert_eq!(r.clips.clips[r.clip.unwrap()].name, "cjrider_cloth_med");
        // A placeholder (rider 3) starts and ends in the same update.
        let Some(clips) = ducati() else { return };
        let mut r = Rider::new(clips.with_cloth(cloth(3)), partners());
        b.velocity.z = -10.0;
        for _ in 0..40 {
            r.update(&input, &b, 1.0, 1.0 / 25.0, false);
            assert_ne!(r.state, 0x12);
        }
    }

    #[test]
    fn throws_pick_the_eject_by_the_impulse() {
        let Some(clips) = ducati() else { return };
        let mut r = Rider::new(clips, partners());
        let rows = Mat3::IDENTITY;
        let mut rand = crate::engine_sound::Lcg::new(1);
        r.throw(rows, Some(Vec3::new(0.0, 0.0, -5.0)), &mut rand);
        assert_eq!((r.state, r.mode), (0xF, 0));
        r.throw(rows, Some(Vec3::new(3.0, 0.0, 0.0)), &mut rand);
        assert_eq!((r.state, r.mode), (0x10, 1));
        assert!(r.thrown);
        r.reset();
        assert!(!r.thrown);
        // Upside down: the duck request with fade 6.
        r.throw(Mat3::from_cols(Vec3::X, -Vec3::Y, -Vec3::Z), None, &mut rand);
        assert_eq!((r.pending, r.fade_rate), (4, 6.0));
    }

    #[test]
    fn the_head_hides_two_levels_below_it() {
        // root → neck → head → (visor, hair_01 → hair_02 → tip), the head at (0, 2, 0).
        let parents = [-1, 0, 1, 2, 2, 4, 5];
        let mut pose: Vec<glam::Mat4> = (0..7).map(|i| glam::Mat4::from_translation(glam::Vec3::new(i as f32, i as f32, 0.0))).collect();
        pose[2] = glam::Mat4::from_translation(glam::Vec3::new(0.0, 2.0, 0.0));
        let tip = pose[6];
        hide_head(&mut pose, &parents, 2);
        let collapsed = glam::Mat4::from_cols(glam::Vec4::ZERO, glam::Vec4::ZERO, glam::Vec4::ZERO, glam::Vec4::new(0.0, 2.0, 0.0, 1.0));
        assert_eq!(&pose[2..6], &[collapsed; 4]);
        assert_eq!(pose[6], tip);
        assert_eq!(pose[1], glam::Mat4::from_translation(glam::Vec3::new(1.0, 1.0, 0.0)));
        assert_eq!(HEAD_HIDES[..HEADS as usize], [true, true, false, true]);
    }

    #[test]
    fn the_snowman_melts_over_a_minute() {
        assert_eq!((melt(0.0), melt(30.0), melt(60.0), melt(90.0)), (0.0, 0.5, 1.0, 1.0));
    }

    #[test]
    fn lod_follows_the_table() {
        assert_eq!((lod(10.0, false), lod(20.0, false), lod(40.0, false), lod(60.0, false)), (0, 1, 2, 4));
        assert_eq!((lod(60.0, true), lod(150.0, true), lod(151.0, true)), (1, 2, 4));
    }

    #[test]
    fn clips_play_at_the_same_rate_at_any_frame_rate() {
        let Some(clips) = ducati() else { return };
        let frames = clips.clips[clips.state(6).unwrap()].frames as f32;
        // The `reset` state plays once: its last frame after (frames - 1) / 25 s.
        for hz in [25.0, 50.0, 60.0, 144.0] {
            let mut r = Rider::new(clips.clone(), partners());
            let mut n = 0;
            while r.state == 6 {
                r.update(&Input::default(), &Bike { rows: Mat3::IDENTITY, wobble: -1.0, gear: 2, ..Default::default() }, 1.0, 1.0 / hz, false);
                n += 1;
            }
            let t = n as f32 / hz - (frames - 1.0) / CLIP_RATE;
            assert!((-1e-3..=1.0 / hz + 1e-3).contains(&t), "{hz}: {t}");
        }
    }
}

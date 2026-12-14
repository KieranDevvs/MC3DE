//! The sound manager's global reverb requests (audio.md "Global reverb"): FUN_00207FF0 keeps the strongest request
//! of the frame, the manager's update FUN_00206DB8 (0x206EDC) sends what changed to the IOP.

/// DAT_00615718: the surface presets (depth, type) by SndFx byte (FUN_00207FB0): none, room, studio A, studio C.
pub const PRESETS: [(f32, u32); 4] = [(0.0, 0), (0.86, 1), (0.32, 2), (0.59, 4)];

/// The manager's reverb fields.
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalReverb {
    /// +0x84 / +0x88: the depth and type last applied.
    pub depth: f32,
    pub kind: u32,
    /// +0x8C / +0x90: the pending ones.
    new_depth: f32,
    new_kind: u32,
    /// +0x98: this frame's strongest request level (0 after each update).
    level: f32,
    /// +0x9C: 1 = depth pending, 2 = type pending.
    flags: u32,
    /// DAT_00619330: the depth last sent (FUN_0044AF60 sends only a change).
    sent: f32,
}

/// What the update sends to the IOP.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReverbCommands {
    /// Depth command 0x100E (FUN_0044AF60 → FUN_003C84A8).
    pub depth: Option<f32>,
    /// Type command 0x100F (FUN_003C8510(1, type, 0, 0)).
    pub kind: Option<u32>,
}

impl Default for GlobalReverb {
    /// The manager's construction (FUN_00205EE0): +0x84..+0x90 from preset 0, +0x98 / +0x9C zero; DAT_00619330 0.
    fn default() -> Self {
        GlobalReverb { depth: 0.0, kind: 0, new_depth: 0.0, new_kind: 0, level: 0.0, flags: 0, sent: 0.0 }
    }
}

impl GlobalReverb {
    /// FUN_00207FF0(level, manager, (depth, type)): kept unless below this frame's level; a depth that differs from
    /// +0x84 becomes pending, and a type that is not 0 and differs from +0x88 too (the flags are rebuilt, so a
    /// stronger request drops a weaker one's).
    pub fn request(&mut self, level: f32, depth: f32, kind: u32) {
        if level < self.level {
            return;
        }
        self.level = level;
        self.flags = 0;
        if self.depth != depth {
            self.new_depth = depth;
            self.flags = 1;
        }
        if kind != 0 && self.kind != kind {
            self.new_kind = kind;
            self.flags |= 2;
        }
    }

    /// FUN_00207FB0: the request for a surface's SndFx byte (the table at 0x615718; past it, nothing).
    pub fn request_preset(&mut self, level: f32, sndfx: i32) {
        if let Some(&(depth, kind)) = usize::try_from(sndfx).ok().and_then(|i| PRESETS.get(i)) {
            self.request(level, depth, kind);
        }
    }

    /// FUN_0044AF60: the depth command, only when it differs from the last one sent.
    fn send_depth(&mut self, depth: f32, out: &mut ReverbCommands) {
        if depth != self.sent {
            out.depth = Some(depth);
            self.sent = depth;
        }
    }

    /// The race set-up FUN_002079F0 (from the loading state FUN_001A99C0): +0x94 = 0, the (0, 0) preset requested at
    /// level 100 and a depth of 0.01 sent, twice (around its vt+0x1C).
    pub fn setup(&mut self) -> ReverbCommands {
        let mut out = ReverbCommands::default();
        for _ in 0..2 {
            self.request(100.0, PRESETS[0].0, PRESETS[0].1);
            self.send_depth(0.01, &mut out);
        }
        out
    }

    /// The manager's update (0x206EDC), with sound on (+4): a pending depth is applied and sent, a pending type
    /// applied and sent; +0x98 is cleared for the next frame. The smoothed send +0x94 (toward +0x84 by 1/60 a frame,
    /// written to the Player Car / Car Impacts / Impacts / Traffic groups' +0x18) only reaches the voices' reverb
    /// command 0x400E, which AUDVAG ignores (0x6E00 returns 1), so it is not kept.
    pub fn update(&mut self) -> ReverbCommands {
        let mut out = ReverbCommands::default();
        if self.flags != 0 {
            if self.flags & 1 != 0 {
                self.depth = self.new_depth;
                self.send_depth(self.new_depth, &mut out);
            }
            if self.flags & 2 != 0 {
                self.kind = self.new_kind;
                out.kind = Some(self.new_kind);
            }
            self.flags = 0;
        }
        self.level = 0.0;
        out
    }
}

/// The siren's request (FUN_00209C20, per frame while it plays): ReverbFurthest + (ReverbClosest − ReverbFurthest) ·
/// the voice's gain (+0x60), capped at 1, as both the level and the depth, with type 4.
pub fn siren_request(furthest: f32, closest: f32, gain: f32) -> (f32, f32, u32) {
    let v = (furthest + (closest - furthest) * gain).min(1.0);
    (v, v, 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_sends_a_small_depth_and_tunnels_switch_on_studio_c() {
        let mut r = GlobalReverb::default();
        assert_eq!(r.setup(), ReverbCommands { depth: Some(0.01), kind: None });
        assert_eq!(r.update(), ReverbCommands::default(), "(0, 0) matches the constructed state");
        // On the road (SndFx 0) nothing changes; in a tunnel (3) the depth and studio C go out together.
        r.request_preset(2.0, 0);
        assert_eq!(r.update(), ReverbCommands::default());
        r.request_preset(2.0, 3);
        assert_eq!(r.update(), ReverbCommands { depth: Some(0.59), kind: Some(4) });
        // Back out: the depth drops to 0, type 0 is never sent (the effect keeps studio C at no depth).
        r.request_preset(2.0, 0);
        assert_eq!(r.update(), ReverbCommands { depth: Some(0.0), kind: None });
        assert_eq!(r.kind, 4);
    }

    #[test]
    fn the_strongest_request_of_the_frame_wins() {
        let mut r = GlobalReverb::default();
        let (level, depth, kind) = siren_request(0.2, 0.8, 1.0);
        r.request(level, depth, kind);
        r.request_preset(2.0, 0);
        assert_eq!(r.update(), ReverbCommands::default(), "the player's (0, 0) at level 2 replaced the siren's");
        r.request_preset(2.0, 1);
        r.request(level, depth, kind);
        assert_eq!(r.update(), ReverbCommands { depth: Some(0.86), kind: Some(1) }, "a weaker request is dropped");
        r.request(level, depth, kind);
        assert_eq!(r.update(), ReverbCommands { depth: Some(0.8), kind: Some(4) }, "alone, the siren's applies");
    }
}

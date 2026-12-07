//! Mix events (A-08, audio.md "Mix events"): `tune/audio/mix/<event>.audeventdata`, loaded by FUN_0020A618 into the
//! sound manager's named events (FUN_00209D30; `InTheZone`, `Agro`, `Roar`, … at manager +0x48..), each ramping the
//! volume and pitch of mix groups in and out. Per frame the manager (FUN_00206980) updates every event
//! (FUN_0020A0F8) and multiplies, per group 0..13, the factors of the events in state 0 / 1 (FUN_0020A268).
#![allow(dead_code)]

use std::path::Path;

/// The manager's mix groups (FUN_00205EE0, +0x10 + 4·i).
pub const GROUPS: [&str; 14] = [
    "Music", "Speech", "Player Car", "Opponent Car", "Car Impacts", "Impacts", "Hud And Checkpoints", "Ambient Effects",
    "Traffic", "CityWalla", "Pause", "Player Car Impact", "Powerups", "Prop Whoosh Bys",
];

/// One quadratic piece (FUN_00204E98): y = a·x² + b·x + c up to `end_x` (= the series' X2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub end_x: f32,
    pub a: f32,
    pub b: f32,
    pub c: f32,
}

/// A curve object (FUN_00204D28): the pieces fitted from `Series0..7` until the first with a −1 field (FUN_00204F98).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixCurve {
    pub pieces: Vec<Piece>,
}

impl MixCurve {
    /// FUN_00204E98 for points (x0, y0), (x1, y1), (x2, y2).
    pub fn fit(p: [f32; 6]) -> Piece {
        let [x0, y0, x1, y1, x2, y2] = p;
        let d = (x1 - x0) * (x2 - x0) * (x2 - x1);
        let a = if d == 0.0 { 0.0 } else { ((x0 * (y1 - y2) + y0 * (x2 - x1) + x1 * y2) - x2 * y1) / d };
        let b = if x2 - x0 == 0.0 { 0.0 } else { (y2 - y0) / (x2 - x0) - a * (x2 + x0) };
        let c = (y0 - a * x0 * x0) - b * x0;
        Piece { end_x: x2, a, b, c }
    }

    /// FUN_00204C60 / FUN_00204B20: the first piece ending at or after x; past the last piece x clamps to its end and
    /// the curve reports finished; no pieces → 1.0 (and finished, FUN_00204CF8).
    pub fn eval(&self, x: f32) -> (f32, bool) {
        let Some(last) = self.pieces.last() else { return (1.0, true) };
        match self.pieces.iter().find(|p| x <= p.end_x) {
            Some(p) => (p.a * x * x + p.b * x + p.c, false),
            None => (last.a * last.end_x * last.end_x + last.b * last.end_x + last.c, true),
        }
    }
}

/// One `GroupID` record (0x94 bytes): the group and its four optional curves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixGroup {
    pub id: usize,
    pub volume_in: Option<MixCurve>,
    pub volume_out: Option<MixCurve>,
    pub pitch_in: Option<MixCurve>,
    pub pitch_out: Option<MixCurve>,
}

/// The parsed event file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixEventData {
    pub groups: Vec<MixGroup>,
}

impl MixEventData {
    /// FUN_0020A618: `NumGroups n`, then `GroupID id { VolumeCurveIn <name> {curve} VolumeCurveOut … PitchCurveIn …
    /// PitchCurveOut … }`; a curve block follows only a non-empty name.
    pub fn parse(text: &str) -> MixEventData {
        let t: Vec<&str> = text.split_whitespace().collect();
        let mut i = 0;
        let mut out = MixEventData::default();
        let keys = ["VolumeCurveIn", "VolumeCurveOut", "PitchCurveIn", "PitchCurveOut"];
        while i < t.len() {
            if t[i] == "GroupID" {
                let id = t.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                let mut g = MixGroup { id, ..Default::default() };
                i += 2;
                // Into the group block.
                while i < t.len() && t[i] != "{" {
                    i += 1;
                }
                i += 1;
                while i < t.len() && t[i] != "}" {
                    if let Some(k) = keys.iter().position(|k| *k == t[i]) {
                        i += 1;
                        // An empty name: the next token is another key or the group's end.
                        let curve = if i < t.len() && !keys.contains(&t[i]) && t[i] != "}" {
                            i += 1; // the name
                            let (c, next) = parse_curve(&t, i);
                            i = next;
                            Some(c)
                        } else {
                            None
                        };
                        match k {
                            0 => g.volume_in = curve,
                            1 => g.volume_out = curve,
                            2 => g.pitch_in = curve,
                            _ => g.pitch_out = curve,
                        }
                    } else {
                        i += 1;
                    }
                }
                i += 1;
                out.groups.push(g);
            } else {
                i += 1;
            }
        }
        out
    }

    pub fn load(path: &Path) -> anyhow::Result<MixEventData> {
        Ok(MixEventData::parse(&mc3_assets::overlay::read_to_string(path)?))
    }
}

/// FUN_00206380's file: `NumCurves n`, then n `Curve { … }` blocks.
pub fn parse_curves(text: &str) -> Vec<MixCurve> {
    let t: Vec<&str> = text.split_whitespace().collect();
    let n: usize = t.iter().position(|k| *k == "NumCurves").and_then(|i| t.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() && out.len() < n {
        if t[i] == "Curve" {
            let (c, next) = parse_curve(&t, i + 1);
            out.push(c);
            i = next;
        } else {
            i += 1;
        }
    }
    out
}

/// A curve block starting at `t[i]` = "{": `MinX`/`MaxX`/`MinY`/`MaxY` and `Series0..7 { X0 … Y2 }`; returns the
/// fitted curve and the index after its closing brace.
fn parse_curve(t: &[&str], mut i: usize) -> (MixCurve, usize) {
    let mut series: Vec<[f32; 6]> = Vec::new();
    if t.get(i) != Some(&"{") {
        return (MixCurve::default(), i);
    }
    i += 1;
    let mut depth = 1;
    let mut cur: Option<[f32; 6]> = None;
    while i < t.len() && depth > 0 {
        match t[i] {
            "{" => depth += 1,
            "}" => {
                depth -= 1;
                if depth == 1 {
                    if let Some(s) = cur.take() {
                        series.push(s);
                    }
                }
            }
            k if k.starts_with("Series") => cur = Some([-1.0; 6]),
            k @ ("X0" | "Y0" | "X1" | "Y1" | "X2" | "Y2") => {
                let v: f32 = t.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(-1.0);
                let idx = match k {
                    "X0" => 0,
                    "Y0" => 1,
                    "X1" => 2,
                    "Y1" => 3,
                    "X2" => 4,
                    _ => 5,
                };
                if let Some(s) = cur.as_mut() {
                    s[idx] = v;
                }
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    let pieces = series.iter().take(8).take_while(|s| s.iter().all(|&v| v != -1.0)).map(|s| MixCurve::fit(*s)).collect();
    (MixCurve { pieces }, i)
}

/// A mix event (FUN_00209D30's object): state 0 ramping in, 1 ramping out, 2 off (the constructor's state), and the
/// time since the last start / stop.
#[derive(Clone, Debug)]
pub struct MixEvent {
    pub name: String,
    pub data: MixEventData,
    pub state: u8,
    pub time: f32,
    /// The out curves' "past the end" flags (curve +4), per group (volume, pitch).
    finished: Vec<(bool, bool)>,
}

impl MixEvent {
    pub fn new(name: &str, data: MixEventData) -> MixEvent {
        let n = data.groups.len();
        MixEvent { name: name.into(), data, state: 2, time: 0.0, finished: vec![(false, false); n] }
    }

    /// FUN_0020A1F0 (through FUN_00206880, unless already in state 0 or 1): ramp in from time 0.
    pub fn start(&mut self) {
        if self.state > 1 {
            self.state = 0;
            self.time = 0.0;
        }
    }

    /// FUN_0020A1E0 (through FUN_00206910): off at once (state 2, +8 = 0).
    pub fn reset(&mut self) {
        self.state = 2;
        self.time = 0.0;
    }

    /// FUN_0020A200 (through FUN_002068D8, only in state 0): ramp out from time 0, the out curves' flags cleared.
    pub fn stop(&mut self) {
        if self.state == 0 {
            self.state = 1;
            self.time = 0.0;
            for f in &mut self.finished {
                *f = (false, false);
            }
        }
    }

    /// FUN_0020A0F8: time += dt; while ramping out, off once every group's out curves report finished (a missing
    /// curve counts as finished).
    pub fn update(&mut self, dt: f32) {
        self.time += dt;
        if self.state == 1 {
            let done = self.data.groups.iter().zip(&self.finished).all(|(g, f)| (g.volume_out.is_none() || f.0) && (g.pitch_out.is_none() || f.1));
            if done {
                self.state = 2;
            }
        }
    }

    /// FUN_0020A268(event, group): (volume clamped to 0..1, pitch), or None when the event leaves the group at 1 / 1.
    pub fn factors(&mut self, group: usize) -> Option<(f32, f32)> {
        if self.state > 1 {
            return None;
        }
        let k = self.data.groups.iter().position(|g| g.id == group)?;
        let g = &self.data.groups[k];
        let (vc, pc) = if self.state == 0 { (&g.volume_in, &g.pitch_in) } else { (&g.volume_out, &g.pitch_out) };
        let (mut v, mut p) = (1.0, 1.0);
        if let Some(c) = vc {
            let (y, f) = c.eval(self.time);
            v = y;
            if self.state == 1 {
                self.finished[k].0 = f;
            }
        }
        if let Some(c) = pc {
            let (y, f) = c.eval(self.time);
            p = y;
            if self.state == 1 {
                self.finished[k].1 = f;
            }
        }
        let v = v.clamp(0.0, 1.0);
        (v != 1.0 || p != 1.0).then_some((v, p))
    }
}

/// FUN_00206980's per-group products over the events.
pub fn group_factors(events: &mut [MixEvent]) -> [(f32, f32); 14] {
    let mut out = [(1.0, 1.0); 14];
    for (gi, o) in out.iter_mut().enumerate() {
        for e in events.iter_mut() {
            if let Some((v, p)) = e.factors(gi) {
                o.0 *= v;
                o.1 *= p;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_passes_through_the_points() {
        let p = MixCurve::fit([0.0, 1.0, 0.25, 0.1, 0.3, 0.02]);
        let y = |x: f32| p.a * x * x + p.b * x + p.c;
        assert!((y(0.0) - 1.0).abs() < 1e-4 && (y(0.25) - 0.1).abs() < 1e-4 && (y(0.3) - 0.02).abs() < 1e-4);
    }

    #[test]
    fn zone_event_ducks_and_recovers() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio/tune/mix/inthezone.audeventdata");
        let Ok(data) = MixEventData::load(&path) else { return };
        assert_eq!(data.groups.len(), 11);
        let mut e = MixEvent::new("InTheZone", data);
        assert!(e.factors(0).is_none(), "off");
        e.start();
        e.update(0.3);
        let (v, _) = e.factors(0).unwrap();
        assert!((v - 0.02).abs() < 0.01, "{v}");
        e.stop();
        for _ in 0..600 {
            group_factors(std::slice::from_mut(&mut e));
            e.update(1.0 / 60.0);
        }
        assert_eq!(e.state, 2);
    }
}

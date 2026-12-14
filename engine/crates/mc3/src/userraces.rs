//! The race editor's user races: the memory card's `file01` (savegame.md, race.md "User races"), and the race a
//! record sets up (FUN_003D3A68, race.md "Racing a user race").
#![allow(dead_code, reason = "the race editor (G-07) and the card writer (X-21) are not ported yet")]

use anyhow::{bail, Result};
use glam::Vec3;
use mc3_assets::race::Race;
use mc3_assets::roadgraph::RoadGraph;

use crate::camfx::Frame;

/// The records saved (15 per city page).
pub const COUNT: usize = 75;
/// One record's size.
pub const RECORD: usize = 0xDC;
/// The checkpoints a record holds (the 0xC0-byte body at +0x1A).
pub const CHECKPOINTS: usize = 32;
/// The file: a 6-byte header (u16 version 5, u16 record size, u16 1) and the records.
pub const FILE_SIZE: usize = 6 + COUNT * RECORD;

/// One packed checkpoint (6 bytes; the sixth is unused).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Checkpoint {
    /// The road edge (DAT_0061B170 +0x3C + 0x14 · edge).
    pub edge: u16,
    /// The position along the edge, / 255.
    pub pos: u8,
    /// The half-width a (the marker radius is a + a/3, or a + 5 from 15).
    pub width: u8,
    /// The marker height c.
    pub height: u8,
}

/// One user race (0xDC bytes).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UserRace {
    /// +0x00, at most 17 characters.
    pub name: String,
    /// +0x12: 0 SD, 1 ATL, 2 DET, 3 TOK.
    pub city: u8,
    /// +0x13: time of day 0..2.
    pub time: u8,
    /// +0x14: weather 0..2.
    pub weather: u8,
    /// +0x15: 7, 4 or 0x14.
    pub race_type: u8,
    /// +0x16: traffic 0..3.
    pub traffic: u8,
    /// +0x17: pedestrians.
    pub peds: u8,
    /// +0x18 (count) and +0x1A.
    pub checkpoints: Vec<Checkpoint>,
    /// +0xDA.
    pub laps: u8,
}

impl UserRace {
    /// FUN_00315D00's record: time 1, weather 0, type 7, traffic 2, pedestrians 3, no checkpoints, one lap.
    pub fn blank(name: String, city: u8) -> Self {
        UserRace { name, city, time: 1, weather: 0, race_type: 7, traffic: 2, peds: 3, checkpoints: Vec::new(), laps: 1 }
    }

    pub fn to_bytes(&self) -> [u8; RECORD] {
        let mut b = [0u8; RECORD];
        let n = self.name.as_bytes();
        let n = &n[..n.len().min(17)];
        b[..n.len()].copy_from_slice(n);
        b[0x12] = self.city;
        b[0x13] = self.time;
        b[0x14] = self.weather;
        b[0x15] = self.race_type;
        b[0x16] = self.traffic;
        b[0x17] = self.peds;
        b[0x18] = self.checkpoints.len().min(CHECKPOINTS) as u8;
        for (i, c) in self.checkpoints.iter().take(CHECKPOINTS).enumerate() {
            let o = 0x1A + 6 * i;
            b[o..o + 2].copy_from_slice(&c.edge.to_le_bytes());
            b[o + 2] = c.pos;
            b[o + 3] = c.width;
            b[o + 4] = c.height;
        }
        b[0xDA] = self.laps;
        b
    }

    pub fn from_bytes(b: &[u8]) -> Self {
        let end = b[..0x12].iter().position(|&c| c == 0).unwrap_or(0x12);
        let count = (b[0x18] as usize).min(CHECKPOINTS);
        let checkpoints = (0..count)
            .map(|i| {
                let o = 0x1A + 6 * i;
                Checkpoint { edge: u16::from_le_bytes([b[o], b[o + 1]]), pos: b[o + 2], width: b[o + 3], height: b[o + 4] }
            })
            .collect();
        UserRace {
            name: String::from_utf8_lossy(&b[..end]).into_owned(),
            city: b[0x12],
            time: b[0x13],
            weather: b[0x14],
            race_type: b[0x15],
            traffic: b[0x16],
            peds: b[0x17],
            checkpoints,
            laps: b[0xDA],
        }
    }
}

impl Checkpoint {
    /// FUN_00501EB8: the point `pos / 255` along the edge's curve.
    pub fn point(&self, graph: &RoadGraph) -> Vec3 {
        graph.edge_point(self.edge, self.pos as f32 / 255.0)
    }

    /// FUN_003161F0's marker sizes: a (+0x120), b = a + a/3, or a + 5 from 15 (+0x124, +0x44: the radius) and
    /// c (+0x11C, +0x40: the height).
    pub fn sizes(&self) -> (f32, f32, f32) {
        let a = self.width as f32;
        let b = if self.width < 15 { a + a / 3.0 } else { a + 5.0 };
        (a, b, self.height as f32)
    }
}

/// FUN_0031AB48: the working copy can be raced (the arcade's race type −1, the editor's race): 2..=32 checkpoints with
/// one more than 40 m (straight line) from the first. The game also accepts it while no road graph is loaded.
pub fn raceable(race: &UserRace, graph: &RoadGraph) -> bool {
    let n = race.checkpoints.len();
    if !(2..=32).contains(&n) {
        return false;
    }
    let first = race.checkpoints[0].point(graph);
    race.checkpoints[1..].iter().any(|c| 40.0 < c.point(graph).distance(first))
}

/// The race type FUN_0031A978 saves: 7, 4 and 0x14 are kept, any other becomes 7.
pub fn saved_type(t: u8) -> u8 {
    if matches!(t, 4 | 7 | 0x14) { t } else { 7 }
}

/// FUN_003D3A68's start direction for a race of two checkpoints or more (the race's start, reset point 0, faces
/// atan2(−x, −z) of it). With r0 / r1 the roads of checkpoints 0 / 1, FUN_00506AD0 takes the second road of the
/// expanded route between them (FUN_00505B48 → FUN_005060A8, 20 long; none for the same road or no route). Without
/// one, or when it is r0, the direction is p1 − p0 with its y replaced by −p0.y (0x3D432C stores 0 before the
/// subtraction), normalised. Otherwise r0's edges are scanned in order for one whose start vertex, then end vertex,
/// leaves by an edge of that next road (vertex +0x18 the first edge, +0x1A the count): the direction is the tangent
/// (+0x0C, not normalised) of the nearer of the edge's two vertices to that vertex (strictly nearer: the edge's
/// other vertex only when they coincide); no such edge gives p1 − p0 as above.
pub fn start_direction(graph: &RoadGraph, c0: &Checkpoint, c1: &Checkpoint) -> Vec3 {
    let p0 = c0.point(graph);
    let straight = || {
        let p1 = c1.point(graph);
        let d = Vec3::new(p1.x - p0.x, 0.0 - p0.y, p1.z - p0.z);
        let l2 = d.length_squared();
        if 0.0 < l2 { d * (1.0 / l2.sqrt()) } else { Vec3::ZERO }
    };
    let r0 = graph.edges[c0.edge as usize].road;
    let r1 = graph.edges[c1.edge as usize].road;
    let next = if r0 == r1 {
        Some(r1)
    } else {
        graph
            .plan_route(r0, r1, None, 20)
            .filter(|p| p.len() < 20)
            .and_then(|plan| graph.expand_route(r0, r1, &plan, 20))
            .and_then(|out| out.get(1).copied())
    };
    let Some(next) = next.filter(|&n| n != r0) else { return straight() };
    let leaves = |v: u16, e: u16| {
        let v = &graph.vertices[v as usize];
        v.edge_count != 0 && (v.first_edge as u32..v.first_edge as u32 + v.edge_count as u32).contains(&(e as u32))
    };
    let next_edges = &graph.roads[next as usize].edges;
    for &e in &graph.roads[r0 as usize].edges {
        let edge = &graph.edges[e as usize];
        for &x in next_edges {
            // From the start vertex: the start unless the end is strictly nearer to it; from the end vertex: the end
            // unless the start is.
            let (at, other) = if leaves(edge.from, x) {
                (edge.from, edge.to)
            } else if leaves(edge.to, x) {
                (edge.to, edge.from)
            } else {
                continue;
            };
            let p = graph.vertices[at as usize].position;
            let near = p.distance_squared(p) < p.distance_squared(graph.vertices[other as usize].position);
            return graph.vertices[if near { at } else { other } as usize].tangent;
        }
    }
    straight()
}

/// FUN_003D3A68 (the race load FUN_003E9FF0's set-up for a session with a user race, +0x48) as the race record the
/// rest of the load reads: the type (+0x15) with two checkpoints or more, else 0; the laps (+0xDA; the front end's
/// override DAT_00619D84 is applied by the caller); `BeforeCountDownLength` 0.5 and `CountDownLength` 3.0 (race state
/// +0x18 / +0x1C); `RaceStartTime` 0 and `FollowMaxDistance` 200. Reset point 0 is checkpoint 0's point facing
/// `start_direction`. The race's checkpoints (FUN_003161F0 for entry k + 1, k from 0) are entries 1.. — and, with more
/// than one lap, entry 0 last (the start is the finish): position the entry's point, a / b / c its sizes, d 0, arrow
/// 5.0, type Normal. `RespawnAllowed` (+0x131) is not written there (the array comes from FUN_003B15E0, not
/// cleared): the port takes 1, the `.rac` default (GU-155). With fewer than two checkpoints the game starts at the
/// origin with no checkpoints; None here (the menus offer such a race to no one, `raceable`).
/// Not here: the opponents (min(session +0x40, 4), none in a network game) placed around the start (FUN_003D3878),
/// and the network game's copy of the working copy into the `N` slots (online only, DAT_00619D5C +0x10 ≥ 0).
pub fn to_race(race: &UserRace, graph: &RoadGraph) -> Option<Race> {
    let n = race.checkpoints.len();
    if n < 2 || race.checkpoints.iter().any(|c| graph.edges.len() <= c.edge as usize) {
        return None;
    }
    let kind = crate::race::RACE_TYPES.get(race.race_type as usize).copied()?;
    let laps = race.laps as i32;
    let p0 = race.checkpoints[0].point(graph);
    let dir = start_direction(graph, &race.checkpoints[0], &race.checkpoints[1]);
    let entries: Vec<&Checkpoint> = if 1 < laps {
        race.checkpoints[1..].iter().chain(std::iter::once(&race.checkpoints[0])).collect()
    } else {
        race.checkpoints[1..].iter().collect()
    };
    let checkpoints: Vec<[f32; 7]> = entries
        .iter()
        .map(|c| {
            let p = c.point(graph);
            let (a, b, h) = c.sizes();
            [p.x, p.y, p.z, a, b, h, 0.0]
        })
        .collect();
    let k = checkpoints.len();
    Some(Race {
        race_type: kind.to_string(),
        laps: Some(laps),
        start_time: 0.0,
        follow_max_distance: Some(mc3_assets::race::FOLLOW_MAX_DISTANCE),
        before_countdown: Some(0.5),
        countdown: Some(3.0),
        player: Some((p0, dir)),
        checkpoints,
        checkpoint_arrow: vec![5.0; k],
        checkpoint_respawn: vec![true; k],
        checkpoint_different: vec![false; k],
        ..Race::default()
    })
}

/// The race editor's editing state (race.md "The editor's editing mode"): the selected entry (e+0x1A), the cursor's
/// checkpoint (edge e+0x1C, position e+0x1E, a e+0x1F, c e+0x20), its free point e+0x24 and road point e+0x30, the
/// move flag DAT_0061646C, the view e+0x13, the HUD message e+0x14, the map e+0x15 / e+0x16 and the camera blend
/// DAT_00616464. The constructor's values are not traced (the caller gives the cursor).
#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    pub selected: Option<usize>,
    pub cursor: Checkpoint,
    pub cursor_point: Vec3,
    pub snapped: Vec3,
    pub moving: bool,
    pub close_view: bool,
    /// e+0x14: a HUD message (slot 0x17) is up.
    pub message: bool,
    /// e+0x15: the map is shown.
    pub map: bool,
    /// e+0x16: select's map (square leaves the map alone while set).
    pub map_held: bool,
    /// DAT_00616464: the camera turns toward the view's angle (set by triangle, cleared at 0.99).
    pub blend: bool,
}

/// One frame's input to [`Editor::update`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EditorInput {
    /// The newly pressed buttons of the editor's pad (`(DAT_006BB588 ^ DAT_006BB57C) & DAT_006BB57C`, pad word bits).
    pub pressed: u32,
    /// The stick bytes (pad +0x544..+0x547: left x, left y, right x, right y).
    pub sticks: [u8; 4],
    /// The HUD map's +0x28 byte (player +0x70 → +0x1C; what sets it is not traced): the cursor speed 400, not 75.
    pub fast: bool,
    /// The front end's screen +0x128 has +0x44 bit 0: R2 / L2 change no song.
    pub songs_locked: bool,
    /// DAT_00619958 +9 or the pause (FUN_00338FF0): no editing this frame.
    pub blocked: bool,
    /// FUN_00296A50(HUD +0x50, 0x17): the HUD message is still running.
    pub message_running: bool,
    /// The frame step DAT_00618E20.
    pub dt: f32,
}

/// What [`Editor::update`] asks of the caller besides the edits and the camera it changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateOutcome {
    /// The sounds started (DAT_006B50C0 + offset, through e+0xB4, FUN_00318AF0), in order.
    pub sounds: Vec<u32>,
    /// The song step: audio event 0x23 (next, R2) or 0x22 (previous, L2).
    pub song: Option<u32>,
    /// FUN_00272BF8(player HUD, 1): the HUD's elements shown.
    pub show_hud: bool,
    /// FUN_00317348 at 0x1F checkpoints: the HUD message (slot 0x18, string 0x64C397).
    pub full: bool,
    /// Square closed the map: the HUD map's vt+0x40(1).
    pub map_closed: bool,
    /// e+0x10 is set: the frame goes to the sub-menu FUN_003181E8 (not ported here).
    pub submenu: bool,
}

/// One FUN_003CA320 call of the editor's draw (race.md "Marker draw"): height c, size a, the style k (0
/// `ctfdropoffcp`, 1 `redcp`, 2 `bluecp`, or `activecp` when DAT_00619B00 is 4), the flares (a6 = 0) and / or the
/// ground discs (a7 = 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkerDraw {
    pub pos: Vec3,
    pub height: f32,
    pub size: f32,
    pub style: u8,
    pub flares: bool,
    pub discs: bool,
}

/// One FUN_003EFB88 label (race.md "The editor's draw"): the text at `pos`'s projection plus `offset` × the frame
/// size, raised 15 px, in the `smallspace` style at scale 1.3 (e+0xB0), its alpha fading from range / 2 to range of
/// the camera's distance.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorLabel {
    pub pos: Vec3,
    pub text: String,
    pub color: [f32; 4],
    pub range: f32,
    pub offset: (f32, f32),
}

/// FUN_00243A00: a 3 × 3 (rows, `m[r * 3 + c]`) as a quaternion (x, y, z, w), the branch by the largest of the trace
/// and the diagonal (FUN_0041D800, ties to the earlier).
fn quat_of(m: [f32; 9]) -> [f32; 4] {
    let tr = m[0] + m[4] + m[8];
    let mut k = if tr < m[0] { if m[0] < m[4] { 2 } else { 1 } } else if tr < m[4] { 2 } else { 0 };
    if [tr, m[0], m[4]][k] < m[8] {
        k = 3;
    }
    let root = |v: f32| if 0.0 < v { v.sqrt() } else { 0.0 };
    match k {
        0 => {
            let w = root(tr + 1.0) * 0.5;
            let f = 0.25 / w;
            [(m[5] - m[7]) * f, (m[6] - m[2]) * f, (m[1] - m[3]) * f, w]
        }
        1 => {
            let x = root(m[0] + m[0] - tr + 1.0) * 0.5;
            let f = 0.25 / x;
            [x, (m[1] + m[3]) * f, (m[2] + m[6]) * f, (m[5] - m[7]) * f]
        }
        2 => {
            let y = root(m[4] + m[4] - tr + 1.0) * 0.5;
            let f = 0.25 / y;
            [(m[1] + m[3]) * f, y, (m[7] + m[5]) * f, (m[6] - m[2]) * f]
        }
        _ => {
            let z = root(m[8] + m[8] - tr + 1.0) * 0.5;
            let f = 0.25 / z;
            [(m[6] + m[2]) * f, (m[5] + m[7]) * f, z, (m[1] - m[3]) * f]
        }
    }
}

/// FUN_002436B8: the slerp from `a` to `b` by `t` (θ = acos |a·b|, none outside ±1), normalised; `a` itself when
/// sin θ is 0.
fn slerp(t: f32, a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let th = if dot <= -1.0 || 1.0 <= dot { 0.0 } else { dot.abs().acos() };
    let s = th.sin();
    if s == 0.0 {
        return a;
    }
    let (wa, wb) = ((th - t * th).sin() * (1.0 / s), (t * th).sin() * (1.0 / s));
    let q: [f32; 4] = std::array::from_fn(|i| wa * a[i] + wb * b[i]);
    let l2 = q.iter().map(|v| v * v).sum::<f32>();
    let k = if 0.0 < l2 { 1.0 / l2.sqrt() } else { 0.0 };
    q.map(|v| v * k)
}

/// FUN_002406D8: a quaternion as the 3 × 3 rows.
fn rows_of(q: [f32; 4]) -> [f32; 9] {
    let [a, b, c, d] = q.map(|v| v * std::f32::consts::SQRT_2);
    [
        1.0 - (b * b + c * c), a * b + c * d, a * c - b * d,
        a * b - c * d, 1.0 - (c * c + a * a), b * c + a * d,
        a * c + b * d, b * c - a * d, 1.0 - (b * b + a * a),
    ]
}

/// FUN_00241918(t, cam, cam, target) on the rotation rows: the slerp from the camera's to the target's, the camera's
/// quaternion negated when their dot is negative (the translation the caller overwrites).
fn blend_rows(cam: &mut Frame, t: f32, target: [f32; 9]) {
    let m = [cam.x, cam.y, cam.z].map(|r| r.to_array()).concat();
    let mut a = quat_of(m.try_into().unwrap());
    let b = quat_of(target);
    if a.iter().zip(&b).map(|(x, y)| x * y).sum::<f32>() < 0.0 {
        a = a.map(|v| -v);
    }
    let r = rows_of(slerp(t, a, b));
    cam.x = Vec3::new(r[0], r[1], r[2]);
    cam.y = Vec3::new(r[3], r[4], r[5]);
    cam.z = Vec3::new(r[6], r[7], r[8]);
}

/// The overhead view's target rows (stored at 0x317B94..0x317BE4: (0.5, 0, 0), (0, 0, −0.7), (0, 0.7, 0), not orthonormal).
const OVERHEAD: [f32; 9] = [0.5, 0.0, 0.0, 0.0, 0.0, -0.7, 0.0, 0.7, 0.0];

/// What an edit asks of the caller: the camera's new place (FUN_00317ED0 / FUN_00316370 jump it to a checkpoint more
/// than 100 m away in the close view or with the map shown, e+0x15) and the sound (DAT_006B50C0 + offset).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EditOutcome {
    pub camera: Option<Vec3>,
    pub sound: Option<u32>,
    /// FUN_00317348 at 0x1F checkpoints: the HUD message (slot 0x18, string 0x64C397).
    pub full: bool,
}

impl Editor {
    pub fn new(cursor: Checkpoint, at: Vec3) -> Self {
        Editor {
            selected: None,
            cursor,
            cursor_point: at,
            snapped: at,
            moving: false,
            close_view: false,
            message: false,
            map: false,
            map_held: false,
            blend: false,
        }
    }

    /// FUN_0031ACE0 → FUN_00315810, the editor object's constructor (0xC0 bytes at DAT_00616468): the cursor's a 25,
    /// c 150, edge 0, position 0, its points at `at` (the page city's first `.loc` record's start beacon, city record
    /// DAT_00619D4C + city · 0x4C → +0x20 → +0x14), the close view (e+0x13 = 1) with the map (e+0x15 = 1), no
    /// selection, message, held map or sub-menu; the random size e+0x19 and DAT_00616465 (the slot) / DAT_00616467 0.
    /// The move flag and the blend are globals it leaves alone (the port starts them clear).
    pub fn start(at: Vec3) -> Self {
        let mut e = Editor::new(Checkpoint { edge: 0, pos: 0, width: 25, height: 150 }, at);
        e.close_view = true;
        e.map = true;
        e
    }

    /// FUN_00318948: entry `i`'s rank among the entries at its point, 1 + the earlier entries within 0.1 m of it.
    pub fn stack_rank(race: &UserRace, graph: &RoadGraph, i: usize) -> usize {
        let p = race.checkpoints[i].point(graph);
        1 + race.checkpoints[..i].iter().filter(|c| c.point(graph).distance(p) < 0.1).count()
    }

    /// FUN_00318ED8 (the renderer's 0x511E98; nothing while DAT_00619958 +9): overhead, the cursor's discs at the
    /// snapped point raised 3 m more (style 0); then each entry's marker at its point when it ranks first there or is
    /// the last: style 1 (`redcp`) for the last with at most one lap and for entry 0 with laps, else 2 (`bluecp`),
    /// flares in the close view, discs overhead; and the labels, every unselected entry's in order, then the
    /// selection's on top.
    pub fn draw_list(&self, race: &UserRace, graph: &RoadGraph) -> (Vec<MarkerDraw>, Vec<EditorLabel>) {
        let mut markers = Vec::new();
        let mut labels = Vec::new();
        if !self.close_view {
            markers.push(MarkerDraw {
                pos: self.snapped + Vec3::new(0.0, 3.0, 0.0),
                height: self.cursor.height as f32,
                size: self.cursor.width as f32,
                style: 0,
                flares: false,
                discs: true,
            });
        }
        let n = race.checkpoints.len();
        let laps = race.laps;
        for (k, c) in race.checkpoints.iter().enumerate() {
            let last = k + 1 == n;
            if Self::stack_rank(race, graph, k) == 1 || last {
                let style = if (last && laps <= 1) || (k == 0 && 1 < laps) { 1 } else { 2 };
                markers.push(MarkerDraw {
                    pos: c.point(graph),
                    height: c.height as f32,
                    size: c.width as f32,
                    style,
                    flares: self.close_view,
                    discs: !self.close_view,
                });
            }
            if Some(k) != self.selected {
                labels.push(self.label(race, graph, k));
            }
        }
        if let Some(s) = self.selected.filter(|&s| s < n) {
            labels.push(self.label(race, graph, s));
        }
        (markers, labels)
    }

    /// FUN_00318B58: entry `i`'s label 4 m above its point. Entry 0 reads `S` (`S-F` with laps) in (0.25, 1, 0.675)
    /// and the last with one lap `F` in (1, 0.2, 0), unless the type is 0x14; any other its index (`%d`) in (0.436,
    /// 0.285, 1). The selection is (1, 0.79, 0.36), or (0.9, 0.5, 0.9) with the move flag. Drawn by FUN_003EFB88 with
    /// the range 70 and offset (0, −0.2 − rank · 0.05) in the close view, 110 and (0, −rank · 0.05) overhead.
    pub fn label(&self, race: &UserRace, graph: &RoadGraph, i: usize) -> EditorLabel {
        let n = race.checkpoints.len();
        let paint = race.race_type == 0x14;
        let (text, mut color) = if i == 0 && !paint {
            (if race.laps < 2 { "S" } else { "S-F" }.to_string(), [0.25, 1.0, 0.675, 1.0])
        } else if i + 1 == n && !paint && race.laps == 1 {
            ("F".to_string(), [1.0, 0.2, 0.0, 1.0])
        } else {
            (i.to_string(), [0.436, 0.285, 1.0, 1.0])
        };
        if Some(i) == self.selected {
            color = if self.moving { [0.9, 0.5, 0.9, 1.0] } else { [1.0, 0.79, 0.36, 1.0] };
        }
        let rank = Self::stack_rank(race, graph, i) as f32;
        let (range, dy) = if self.close_view { (70.0, -0.2 - rank * 0.05) } else { (110.0, -(rank * 0.05)) };
        EditorLabel { pos: race.checkpoints[i].point(graph) + Vec3::new(0.0, 4.0, 0.0), text, color, range, offset: (0.0, dy) }
    }

    /// FUN_00318360, the editing mode's pad update (the label 0x64C414 it draws is not here). R2 / L2 step the song
    /// unless `songs_locked` (R2 first; both show the HUD); L3 toggles the move flag, from clear first taking the
    /// nearest checkpoint. With the sub-menu (e+0x10) the frame goes there; blocked frames stop here. Else no
    /// checkpoints clear the selection; a finished message (`message_running` false while e+0x14) clears e+0x14 and
    /// the map; the cursor moves and snaps; then R1 / L1 (step, or the nearest without a selection; sound +0xC8 /
    /// +0xC0), cross (add, or clear the move flag), circle (remove), triangle (the view, the blend; +0xB8), up / down
    /// (height), left / right (width), select (the map held: e+0x15 = 1, e+0x16 flips; +0xD4) and square (unless held,
    /// the map flips and shows the HUD, closing calls the map's vt+0x40(1); +0xC8), in that order. The camera's jumps
    /// are applied to `cam`.
    pub fn update(&mut self, input: &EditorInput, race: &mut UserRace, graph: &RoadGraph, cam: &mut Frame, submenu: bool) -> UpdateOutcome {
        let mut out = UpdateOutcome::default();
        let b = input.pressed;
        if b & 2 != 0 && !input.songs_locked {
            out.show_hud = true;
            out.song = Some(0x23);
        } else if b & 1 != 0 && !input.songs_locked {
            out.show_hud = true;
            out.song = Some(0x22);
        }
        let jump = |cam: &mut Frame, p: Option<Vec3>| {
            if let Some(p) = p {
                cam.pos = p;
            }
        };
        if b & 0x200 != 0 {
            if !self.moving {
                let o = self.nearest(race, graph, cam.pos, self.map);
                jump(cam, o.camera);
            }
            self.moving = !self.moving;
        }
        if submenu {
            out.submenu = true;
            return out;
        }
        if input.blocked {
            return out;
        }
        if race.checkpoints.is_empty() {
            self.selected = None;
        }
        if self.message {
            out.show_hud = true;
            if !input.message_running {
                self.message = false;
                self.map = false;
            }
        }
        self.cursor_move(input.sticks, input.fast, input.dt, cam);
        self.snap(race, graph, cam);
        for (bit, back, sound) in [(8, false, 0xC8), (4, true, 0xC0)] {
            if b & bit != 0 {
                let p = if self.selected.is_none() {
                    self.nearest(race, graph, cam.pos, self.map).camera
                } else {
                    self.step(race, graph, back, cam.pos, self.map)
                };
                jump(cam, p);
                out.sounds.push(sound);
            }
        }
        if b & 0x40 != 0 {
            if !self.moving {
                let o = self.add(race);
                out.full |= o.full;
                out.sounds.extend(o.sound);
            } else {
                self.moving = false;
            }
        }
        if b & 0x20 != 0 && !race.checkpoints.is_empty() {
            let o = self.remove(race, graph, cam.pos, self.map);
            jump(cam, o.camera);
            out.sounds.extend(o.sound);
        }
        if b & 0x10 != 0 {
            self.close_view = !self.close_view;
            self.blend = true;
            out.sounds.push(0xB8);
        }
        for (bit, f) in [(0x1000, true), (0x4000, false)] {
            if b & bit != 0 {
                out.sounds.extend(self.height(race, f).sound);
            }
        }
        for (bit, f) in [(0x8000, false), (0x2000, true)] {
            if b & bit != 0 {
                out.sounds.extend(self.width(race, f).sound);
            }
        }
        if b & 0x100 != 0 {
            self.map = true;
            self.map_held = !self.map_held;
            out.sounds.push(0xD4);
        }
        if b & 0x80 != 0 && !self.map_held {
            self.map = !self.map;
            out.show_hud = true;
            out.map_closed = !self.map;
            out.sounds.push(0xC8);
        }
        out
    }

    /// FUN_00317480: the cursor's stick move. Each stick byte b gives dz((b − 127.5) / 127.5 clamped to ±1, 0.3)
    /// (FUN_0058EF38) × the speed (75, or 400 when `fast`) × `dt`. The overhead view moves the cursor by the right
    /// stick (x by x, z by y). The close view adds the left x to the turn and: turns the camera about its own x by
    /// the left y in degrees, undone when asin of its z row's y leaves ±0.75; moves the cursor along the camera's z
    /// row by the right y (× 0.25 when fast); turns the camera about the world y by −turn / 40 (/ 160 when fast).
    /// The cursor then goes back to the snapped point when it is more than 20 m from it in the close view, or when
    /// neither scaled move passes ±0.5; else without the move flag the selection clears.
    pub fn cursor_move(&mut self, sticks: [u8; 4], fast: bool, dt: f32, cam: &mut Frame) {
        let speed = if fast { 400.0 } else { 75.0 };
        let s = |b: u8| speed * crate::garage::dead_zone(((b as f32 - 127.5) * 0.007_843_138).clamp(-1.0, 1.0), 0.3) * dt;
        let [lx, ly, rx, ry] = sticks;
        let mut turn = s(rx);
        let mut fwd = s(ry);
        if self.close_view {
            turn += s(lx);
            let pitch = s(ly);
            if fast {
                turn /= 160.0;
                fwd *= 0.25;
            } else {
                turn /= 40.0;
            }
            let pi = std::f32::consts::PI;
            cam.rot_own_x(pitch * pi / 180.0);
            let k = cam.z.y.asin();
            if k < -0.75 || 0.75 < k {
                cam.rot_own_x(-pitch * pi / 180.0);
            }
            self.cursor_point += fwd * cam.z;
            cam.rot_world_y(-turn);
        } else {
            self.cursor_point.x += turn;
            self.cursor_point.z += fwd;
        }
        let d = self.cursor_point.distance(self.snapped);
        if (20.0 < d && self.close_view) || (turn.abs() <= 0.5 && fwd.abs() <= 0.5) {
            self.cursor_point = self.snapped;
        } else if !self.moving {
            self.selected = None;
        }
    }

    /// FUN_003179B0: the cursor's road snap and the camera. The query is the cursor's x / z at the last snapped
    /// height; its nearest edge (FUN_00501BD8 overhead, FUN_00501880 close; none does nothing), the parameter
    /// (FUN_00502410) and point give the snapped point, the cursor's edge and position (t × 255), copied to the
    /// selection with the move flag. The camera eases 0.1 of the way to (x, road y + 70, z + 3) overhead (the snapped
    /// point then sits 3 m up), or (x, road y + 4, z) close; with the blend its rows slerp (FUN_00241918) toward the
    /// overhead rows by camera y / (road y + 70), or toward Rx(k · π/2 − π/2) close with k = 1 − (camera y − (road
    /// y + 4)) / (road y + 70), until k reaches 0.99 (the blend ends). Close, the camera stays 0.5 m above the road
    /// point of the snapped point. The caller then centres traffic view 0 on the camera with +8 = 50
    /// (FUN_00502D98).
    pub fn snap(&mut self, race: &mut UserRace, graph: &RoadGraph, cam: &mut Frame) {
        let q = Vec3::new(self.cursor_point.x, self.snapped.y, self.cursor_point.z);
        let edge = if self.close_view { graph.nearest_edge_3d(q) } else { graph.nearest_edge(q) };
        let Some(edge) = edge.filter(|&e| (e as usize) < graph.edges.len()) else { return };
        let t = graph.nearest_t(edge, q);
        let road = graph.edge_point(edge, t);
        self.snapped = road;
        self.cursor.edge = edge;
        self.cursor.pos = (t * 255.0) as u8;
        if self.moving {
            if let Some(c) = self.selected.and_then(|i| race.checkpoints.get_mut(i)) {
                c.edge = edge;
                c.pos = self.cursor.pos;
            }
        }
        let ease = |cam: &Frame, to: Vec3| cam.pos + (to - cam.pos) * 0.1;
        if !self.close_view {
            self.snapped.y += 3.0;
            let to = Vec3::new(road.x, road.y + 70.0, road.z + 3.0);
            let p = ease(cam, to);
            if self.blend {
                let k = p.y / (road.y + 70.0);
                if 0.99 <= k {
                    self.blend = false;
                } else {
                    blend_rows(cam, k, OVERHEAD);
                }
            }
            cam.pos = p;
        } else {
            let to = Vec3::new(road.x, road.y + 4.0, road.z);
            let p = ease(cam, to);
            if self.blend {
                let k = 1.0 - (p.y - to.y) / (road.y + 70.0);
                if 0.99 <= k {
                    self.blend = false;
                } else {
                    let (s, c) = (k * std::f32::consts::FRAC_PI_2 - std::f32::consts::FRAC_PI_2).sin_cos();
                    blend_rows(cam, k, [1.0, 0.0, 0.0, 0.0, c, s, 0.0, -s, c]);
                }
            }
            cam.pos = p;
            let y = graph.edge_point(edge, graph.nearest_t(edge, self.snapped)).y;
            if cam.pos.y < y + 0.5 {
                cam.pos.y = y + 0.5;
            }
        }
    }

    /// The cursor takes entry `i` (its fields, and both points at the entry's point); the camera jump.
    fn take(&mut self, race: &UserRace, graph: &RoadGraph, i: usize, camera: Vec3, map: bool) -> Option<Vec3> {
        let c = race.checkpoints[i];
        let p = c.point(graph);
        self.selected = Some(i);
        self.cursor = c;
        self.cursor_point = p;
        self.snapped = p;
        (100.0 < camera.distance(p) && (self.close_view || map)).then_some(p)
    }

    /// FUN_00317348 (cross): below 0x1F checkpoints the cursor's checkpoint is added and selected (sound +0xAC).
    pub fn add(&mut self, race: &mut UserRace) -> EditOutcome {
        if 0x1F <= race.checkpoints.len() {
            return EditOutcome { full: true, ..EditOutcome::default() };
        }
        self.selected = Some(race.checkpoints.len());
        race.checkpoints.push(self.cursor);
        EditOutcome { sound: Some(0xAC), ..EditOutcome::default() }
    }

    /// FUN_003171E0 (circle): the selected checkpoint (the nearest without one) is removed, the later ones moving
    /// down; the selection clears (sound +0xB0). The game overwrites a removed last entry with edge 10000, position
    /// 0x80, a 25, c 150 past the count; the port's list just shortens.
    pub fn remove(&mut self, race: &mut UserRace, graph: &RoadGraph, camera: Vec3, map: bool) -> EditOutcome {
        if race.checkpoints.is_empty() {
            return EditOutcome::default();
        }
        let mut out = EditOutcome::default();
        if self.selected.is_none() {
            out = self.nearest(race, graph, camera, map);
        }
        if let Some(i) = self.selected.filter(|&i| i < race.checkpoints.len()) {
            race.checkpoints.remove(i);
        }
        self.selected = None;
        out.sound = Some(0xB0);
        out
    }

    /// FUN_00317ED0(e, back) (R1 / L1 with a selection): the next or previous checkpoint, wrapping (from none, the
    /// first).
    pub fn step(&mut self, race: &UserRace, graph: &RoadGraph, back: bool, camera: Vec3, map: bool) -> Option<Vec3> {
        let n = race.checkpoints.len() as i32;
        if n == 0 {
            return None;
        }
        let i = match self.selected {
            None => 0,
            Some(s) => s as i32 + if back { -1 } else { 1 },
        };
        let i = if n <= i { 0 } else if i < 0 { n - 1 } else { i };
        self.take(race, graph, i as usize, camera, map)
    }

    /// FUN_00316370: from the selected entry's distance to the cursor point (10000 without one), each other entry in
    /// order within that + 0.1 m becomes the best; with a selection, the first such entry after it is taken at once
    /// (no camera jump), else the last best — or, with a selection, the first one found.
    pub fn nearest(&mut self, race: &UserRace, graph: &RoadGraph, camera: Vec3, map: bool) -> EditOutcome {
        let n = race.checkpoints.len();
        if n == 0 {
            return EditOutcome::default();
        }
        let sel = self.selected.filter(|&s| s < n);
        let mut best = sel.map_or(10000.0, |s| race.checkpoints[s].point(graph).distance(self.cursor_point));
        let mut pick = sel;
        let mut first = None;
        for k in 0..n {
            if Some(k) == sel {
                continue;
            }
            let p = race.checkpoints[k].point(graph);
            let d = p.distance(self.cursor_point);
            if d < best + 0.1 {
                first.get_or_insert(k);
                pick = Some(k);
                best = d;
                if sel.is_some_and(|s| s < k) {
                    let c = race.checkpoints[k];
                    self.selected = Some(k);
                    self.cursor = c;
                    self.cursor_point = p;
                    return EditOutcome::default();
                }
            }
        }
        if sel.is_some() && first.is_some() {
            pick = first;
        }
        let camera = pick.and_then(|k| self.take(race, graph, k, camera, map));
        EditOutcome { camera, ..EditOutcome::default() }
    }

    /// Up / down: the cursor's height c += 5 while below 200, −= 5 while above 15, copied to the selection (sound
    /// +0xC8).
    pub fn height(&mut self, race: &mut UserRace, up: bool) -> EditOutcome {
        if up && self.cursor.height < 200 {
            self.cursor.height += 5;
        } else if !up && 15 < self.cursor.height {
            self.cursor.height -= 5;
        }
        if let Some(c) = self.selected.and_then(|i| race.checkpoints.get_mut(i)) {
            c.height = self.cursor.height;
        }
        EditOutcome { sound: Some(0xC8), ..EditOutcome::default() }
    }

    /// Left / right: the cursor's width a −= 1 from 4, += 1 below 25, copied to the selection (sound +0xC8).
    pub fn width(&mut self, race: &mut UserRace, wider: bool) -> EditOutcome {
        if wider && self.cursor.width < 25 {
            self.cursor.width += 1;
        } else if !wider && 4 <= self.cursor.width {
            self.cursor.width -= 1;
        }
        if let Some(c) = self.selected.and_then(|i| race.checkpoints.get_mut(i)) {
            c.width = self.cursor.width;
        }
        EditOutcome { sound: Some(0xC8), ..EditOutcome::default() }
    }
}

/// The 75 saved races.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserRaces(pub Vec<UserRace>);

impl Default for UserRaces {
    /// FUN_00315D00: records 0..59 `<city> <n>` by group of 15 (n = 0..14), records 60..74 `N <n>` (n = 1..15) in
    /// city 0.
    fn default() -> Self {
        const CITIES: [&str; 4] = ["SD ", "ATL ", "DET ", "TOK "];
        let mut v = Vec::with_capacity(COUNT);
        for i in 0..60 {
            v.push(UserRace::blank(format!("{}{}", CITIES[i / 15], i % 15), (i / 15) as u8));
        }
        for n in 1..=15 {
            v.push(UserRace::blank(format!("N {n}"), 0));
        }
        UserRaces(v)
    }
}

impl UserRaces {
    /// FUN_0031A370(page, slot): record page · 15 + slot as the working copy (the caller keeps the slot,
    /// DAT_00616465).
    pub fn pick(&self, page: usize, slot: usize) -> Option<UserRace> {
        self.0.get(page * 15 + slot).cloned()
    }

    /// FUN_0031A978(e, slot): the working copy's type put right (`saved_type`) and all of it copied into record
    /// page · 15 + slot (the page is DAT_00619B10's city). The game then writes `file01` (SaveRaceEditorData,
    /// FUN_001B0C20(manager, 1, 0, 0, 0)) when a save is loaded (manager +0x293E0), the editor's e+0x10 set while it
    /// runs (FUN_003181E8), the front end's +0x21A = 0 and FUN_003466E0; without a save only the pause closes
    /// (FUN_0033B2A8). The port keeps the records in the profile's save (`Save::user_races`).
    pub fn store(&mut self, page: usize, slot: usize, working: &mut UserRace) {
        working.race_type = saved_type(working.race_type);
        if let Some(r) = self.0.get_mut(page * 15 + slot) {
            *r = working.clone();
        }
    }

    pub fn to_file(&self) -> Vec<u8> {
        let mut f = Vec::with_capacity(FILE_SIZE);
        for w in [5u16, RECORD as u16, 1] {
            f.extend_from_slice(&w.to_le_bytes());
        }
        for r in &self.0 {
            f.extend_from_slice(&r.to_bytes());
        }
        f
    }

    pub fn from_file(f: &[u8]) -> Result<Self> {
        if f.len() < FILE_SIZE {
            bail!("file01 is {} bytes, expected {FILE_SIZE}", f.len());
        }
        let w = |i: usize| u16::from_le_bytes([f[2 * i], f[2 * i + 1]]);
        if w(0) != 5 || w(1) != RECORD as u16 {
            bail!("file01 header {} / {:#x}, expected 5 / 0xDC", w(0), w(1));
        }
        Ok(UserRaces((0..COUNT).map(|i| UserRace::from_bytes(&f[6 + i * RECORD..6 + (i + 1) * RECORD])).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sd_graph() -> Option<RoadGraph> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/city/sd/sd_city.aib");
        RoadGraph::load(p).ok()
    }

    #[test]
    fn editor_edits() {
        let Some(g) = sd_graph() else { return };
        let e = (0..g.edges.len() as u16).find(|&e| 60.0 < g.edges[e as usize].length()).unwrap();
        let mut r = UserRace::blank("T".into(), 0);
        let at = |pos: u8| Checkpoint { edge: e, pos, width: 25, height: 150 };
        let mut ed = Editor::new(at(0), g.edge_point(e, 0.0));
        assert_eq!(ed.add(&mut r).sound, Some(0xAC));
        ed.cursor = at(255);
        ed.add(&mut r);
        ed.cursor = at(128);
        ed.add(&mut r);
        assert_eq!(ed.selected, Some(2));
        // Height and width limits, copied to the selection.
        for _ in 0..20 {
            ed.height(&mut r, true);
        }
        assert_eq!(r.checkpoints[2].height, 200);
        ed.width(&mut r, true);
        assert_eq!(ed.cursor.width, 25);
        for _ in 0..30 {
            ed.width(&mut r, false);
        }
        assert_eq!(r.checkpoints[2].width, 3);
        // Stepping wraps.
        ed.step(&r, &g, false, Vec3::ZERO, false);
        assert_eq!(ed.selected, Some(0));
        ed.step(&r, &g, true, Vec3::ZERO, false);
        assert_eq!(ed.selected, Some(2));
        // The nearest to the cursor at the edge's end is entry 1.
        ed.selected = None;
        ed.cursor_point = g.edge_point(e, 1.0);
        ed.nearest(&r, &g, ed.cursor_point, true);
        assert_eq!(ed.selected, Some(1));
        ed.remove(&mut r, &g, Vec3::ZERO, false);
        assert_eq!(r.checkpoints.len(), 2);
        assert_eq!(r.checkpoints[1].pos, 128);
        assert_eq!(ed.selected, None);
        r.checkpoints = vec![at(0); 0x1F];
        assert!(ed.add(&mut r).full);
    }

    #[test]
    fn camera_blend() {
        // An orthonormal matrix survives the quaternion round trip in every branch.
        for m in [Mat3Rows::IDENTITY, Mat3Rows::rx(2.5), Mat3Rows::ry(3.0), Mat3Rows::rz(-2.9)] {
            let r = rows_of(quat_of(m.0));
            assert!(r.iter().zip(m.0).all(|(a, b)| (a - b).abs() < 1e-5), "{r:?} {m:?}");
        }
        // The full blend reaches the overhead rows' quaternion normalised: (−0.682, 0, 0, 0.731), about 86° about x,
        // so the camera looks nearly straight down (the stored rows are not orthonormal).
        let mut cam = Frame { x: Vec3::X, y: Vec3::Y, z: Vec3::Z, pos: Vec3::ZERO };
        blend_rows(&mut cam, 1.0, OVERHEAD);
        assert!((cam.z - Vec3::new(0.0, 0.9977, 0.0688)).length() < 1e-3, "{cam:?}");
        assert!((cam.y - Vec3::new(0.0, 0.0688, -0.9977)).length() < 1e-3, "{cam:?}");
        // t = 0 keeps the camera.
        let mut cam = Frame { x: Vec3::X, y: Vec3::Y, z: Vec3::Z, pos: Vec3::ZERO };
        blend_rows(&mut cam, 0.0, OVERHEAD);
        assert!((cam.z - Vec3::Z).length() < 1e-6);
    }

    #[derive(Debug)]
    struct Mat3Rows([f32; 9]);
    impl Mat3Rows {
        const IDENTITY: Self = Mat3Rows([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        fn of(m: glam::Mat3) -> Self {
            Mat3Rows([m.x_axis, m.y_axis, m.z_axis].map(|c| c.to_array()).concat().try_into().unwrap())
        }
        fn rx(a: f32) -> Self {
            Self::of(glam::Mat3::from_rotation_x(a))
        }
        fn ry(a: f32) -> Self {
            Self::of(glam::Mat3::from_rotation_y(a))
        }
        fn rz(a: f32) -> Self {
            Self::of(glam::Mat3::from_rotation_z(a))
        }
    }

    #[test]
    fn editor_draw() {
        let Some(g) = sd_graph() else { return };
        let e = (0..g.edges.len() as u16).find(|&e| 60.0 < g.edges[e as usize].length()).unwrap();
        let at = |pos: u8| Checkpoint { edge: e, pos, width: 20, height: 100 };
        let mut r = UserRace::blank("T".into(), 0);
        r.checkpoints = vec![at(0), at(0), at(128), at(255)];
        let mut ed = Editor::start(g.edge_point(e, 0.0));
        assert!(ed.close_view && ed.map && ed.cursor.width == 25 && ed.cursor.height == 150);
        assert_eq!(Editor::stack_rank(&r, &g, 1), 2);
        ed.selected = Some(2);
        let (m, l) = ed.draw_list(&r, &g);
        // Entry 1 shares entry 0's point: no marker. One lap: the last is red.
        assert_eq!(m.iter().map(|m| m.style).collect::<Vec<_>>(), [2, 2, 1]);
        assert!(m.iter().all(|m| m.flares && !m.discs));
        assert_eq!(l.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["S", "1", "F", "2"]);
        assert_eq!(l[1].offset, (0.0, -0.2 - 2.0 * 0.05));
        assert_eq!(l[3].color, [1.0, 0.79, 0.36, 1.0]);
        // Overhead with laps: the cursor's discs first, entry 0 red, the last blue, `S-F`.
        ed.close_view = false;
        r.laps = 3;
        let (m, l) = ed.draw_list(&r, &g);
        assert_eq!(m.iter().map(|m| m.style).collect::<Vec<_>>(), [0, 1, 2, 2]);
        assert_eq!(l[0].text, "S-F");
        assert_eq!(l[2].text, "3");
        assert_eq!(l[0].range, 110.0);
    }

    #[test]
    fn editor_pad_update() {
        let Some(g) = sd_graph() else { return };
        let e = (0..g.edges.len() as u16).find(|&e| 60.0 < g.edges[e as usize].length()).unwrap();
        let p0 = g.edge_point(e, 0.5);
        let mut r = UserRace::blank("T".into(), 0);
        let mut ed = Editor::new(Checkpoint { edge: e, pos: 128, width: 25, height: 150 }, p0);
        let mut cam = Frame { x: Vec3::X, y: Vec3::Y, z: Vec3::Z, pos: p0 + Vec3::new(0.0, 70.0, 3.0) };
        let idle = EditorInput { sticks: [128; 4], dt: 1.0 / 60.0, ..EditorInput::default() };
        // A still frame snaps the cursor to its own edge; overhead, the snapped point sits 3 m up.
        let o = ed.update(&idle, &mut r, &g, &mut cam, false);
        assert_eq!(o, UpdateOutcome::default());
        assert_eq!(ed.cursor.edge, g.nearest_edge(p0).unwrap());
        assert!((ed.snapped.y - (g.edge_point(ed.cursor.edge, ed.cursor.pos as f32 / 255.0).y + 3.0)).abs() < 0.5);
        // Cross adds, R1 steps (with a selection), triangle turns to the close view and starts the blend.
        let o = ed.update(&EditorInput { pressed: 0x40 | 0x10, ..idle }, &mut r, &g, &mut cam, false);
        assert_eq!(o.sounds, [0xAC, 0xB8]);
        assert_eq!(r.checkpoints.len(), 1);
        assert!(ed.close_view && ed.blend);
        // A full right push overhead moves the cursor 75 / 60 m along x... then snaps back (the small-move rule
        // only spares moves over 0.5 m).
        ed.close_view = false;
        let x0 = ed.cursor_point.x;
        ed.cursor_move([128, 128, 255, 128], false, 1.0 / 60.0, &mut cam);
        assert!((ed.cursor_point.x - x0 - 1.25).abs() < 1e-3);
        assert_eq!(ed.selected, None);
        // The sub-menu takes the frame; songs.
        let o = ed.update(&EditorInput { pressed: 2, ..idle }, &mut r, &g, &mut cam, true);
        assert!(o.submenu && o.show_hud && o.song == Some(0x23));
        let o = ed.update(&EditorInput { pressed: 1, songs_locked: true, ..idle }, &mut r, &g, &mut cam, false);
        assert_eq!(o.song, None);
        // Select holds the map; square is then ignored.
        let o = ed.update(&EditorInput { pressed: 0x100, ..idle }, &mut r, &g, &mut cam, false);
        assert!(ed.map && ed.map_held && o.sounds == [0xD4]);
        let o = ed.update(&EditorInput { pressed: 0x80, ..idle }, &mut r, &g, &mut cam, false);
        assert!(ed.map && o.sounds.is_empty());
    }

    #[test]
    fn user_race_set_up() {
        let Some(g) = sd_graph() else { return };
        // Two checkpoints on one edge: the same road, so the direction is the straight one.
        let e = (0..g.edges.len() as u16).find(|&e| 60.0 < g.edges[e as usize].length()).unwrap();
        let mut r = UserRace::blank("T".into(), 0);
        r.checkpoints = vec![
            Checkpoint { edge: e, pos: 0, width: 25, height: 150 },
            Checkpoint { edge: e, pos: 255, width: 10, height: 150 },
        ];
        assert!(raceable(&r, &g));
        let race = to_race(&r, &g).unwrap();
        assert_eq!(race.race_type, "cp_ordered");
        assert_eq!(race.checkpoints.len(), 1);
        let (p0, d) = race.player.unwrap();
        let p1 = g.edge_point(e, 1.0);
        assert_eq!(p0, g.edge_point(e, 0.0));
        let want = Vec3::new(p1.x - p0.x, -p0.y, p1.z - p0.z).normalize();
        assert!((d - want).length() < 1e-5);
        assert_eq!(race.checkpoints[0][3..6], [10.0, 10.0 + 10.0 / 3.0, 150.0]);
        // Laps: the start is the last checkpoint.
        r.laps = 3;
        let race = to_race(&r, &g).unwrap();
        assert_eq!(race.checkpoints.len(), 2);
        assert_eq!(race.checkpoints[1][..3], p0.to_array());
        assert_eq!(race.checkpoints[1][3..5], [25.0, 30.0]);
        r.checkpoints.truncate(1);
        assert!(to_race(&r, &g).is_none());
        assert!(!raceable(&r, &g));
    }

    #[test]
    fn defaults_and_round_trip() {
        let mut u = UserRaces::default();
        assert_eq!(u.0.len(), COUNT);
        assert_eq!(u.0[0].name, "SD 0");
        assert_eq!(u.0[59].name, "TOK 14");
        assert_eq!(u.0[59].city, 3);
        assert_eq!(u.0[74].name, "N 15");
        u.0[3].checkpoints = vec![Checkpoint { edge: 513, pos: 128, width: 25, height: 150 }; 2];
        u.0[3].laps = 10;
        let f = u.to_file();
        assert_eq!(f.len(), 16_506);
        assert_eq!(&f[..6], &[5, 0, 0xDC, 0, 1, 0]);
        let r = 6 + 3 * RECORD;
        assert_eq!(f[r + 0x18], 2);
        assert_eq!(&f[r + 0x1A..r + 0x1F], &[1, 2, 128, 25, 150]);
        assert_eq!(f[r + 0xDA], 10);
        assert_eq!(UserRaces::from_file(&f).unwrap(), u);
        // The editor's save and pick: the type put right, page · 15 + slot.
        let mut w = u.pick(2, 4).unwrap();
        assert_eq!(w.name, "DET 4");
        w.race_type = 9;
        w.laps = 5;
        u.store(1, 3, &mut w);
        assert_eq!(w.race_type, 7);
        assert_eq!(u.0[18], w);
    }
}

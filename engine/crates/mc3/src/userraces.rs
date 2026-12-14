//! The race editor's user races: the memory card's `file01` (savegame.md, race.md "User races"), and the race a
//! record sets up (FUN_003D3A68, race.md "Racing a user race").
#![allow(dead_code, reason = "the race editor (G-07) and the card writer (X-21) are not ported yet")]

use anyhow::{bail, Result};
use glam::Vec3;
use mc3_assets::race::Race;
use mc3_assets::roadgraph::RoadGraph;

/// The records saved (15 per city page).
pub const COUNT: usize = 75;
/// One record's size.
pub const RECORD: usize = 0xDC;
/// The checkpoints a record holds (the 0xC0-byte body at +0x1A).
pub const CHECKPOINTS: usize = 32;
/// The file: a 6-byte header (u16 version 5, u16 record size, u16 1) and the records.
pub const FILE_SIZE: usize = 6 + COUNT * RECORD;

/// One packed checkpoint (6 bytes; the sixth is unused).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
/// move flag DAT_0061646C and the view e+0x13. The constructor's values are not traced (the caller gives the cursor).
#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    pub selected: Option<usize>,
    pub cursor: Checkpoint,
    pub cursor_point: Vec3,
    pub snapped: Vec3,
    pub moving: bool,
    pub close_view: bool,
}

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
        Editor { selected: None, cursor, cursor_point: at, snapped: at, moving: false, close_view: false }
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
    }
}

//! Race definitions (`tune/race/<city>/<type>/<difficulty>/*.rac`, race.md; parser FUN_003D49D0).
//!
//! The file is lines of `Key values`, some followed by a `{ … }` block. [`parse_tree`] reads that shape for every
//! section; [`Race`] extracts the parts the engine uses so far: the header, the player start, checkpoints,
//! opponents and the cutscene list.

#[cfg(test)]
use crate::fs::OnDisk as _;
use anyhow::{Result, bail};
use glam::Vec3;

/// One line (`key` and its words) and its `{ … }` block, if any.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub key: String,
    pub args: Vec<String>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn child(&self, key: &str) -> Option<&Node> {
        self.children.iter().find(|n| n.key.eq_ignore_ascii_case(key))
    }

    fn floats(&self) -> Vec<f32> {
        self.args.iter().filter_map(|a| a.parse().ok()).collect()
    }

    fn vec3s(&self) -> Option<(Vec3, Vec3)> {
        match self.floats()[..] {
            [x, y, z, dx, dy, dz, ..] => Some((Vec3::new(x, y, z), Vec3::new(dx, dy, dz))),
            _ => None,
        }
    }
}

/// FUN_00408050: `[RedoStartCutOnLap n] [NumOfLaps n] numWaypoints n` + n `Waypoint` lines, `numEdges m` + m
/// `edge from to weight flag` lines (from −1 = the start node, to −1 = the end node; at most eight per node).
fn parse_route(b: &Node) -> Route {
    let int = |k: &str| b.child(k).and_then(|c| c.args.first()).and_then(|v| v.parse::<f32>().ok()).map(|v| v as i32);
    let mut route = Route { redo_start_cut: int("RedoStartCutOnLap").is_some_and(|v| v > 0), laps: int("NumOfLaps").unwrap_or(1), nodes: Vec::new() };
    for c in b.children.iter().filter(|c| c.key.eq_ignore_ascii_case("Waypoint")) {
        let f = c.floats();
        let g = |i: usize| f.get(i).copied().unwrap_or(-1.0);
        let scale = if g(4) < 0.01 { 1.0 } else { g(4) * 0.01 };
        let speed = if g(5) < 0.01 { 1.0 } else { g(5) * 0.44704 };
        route.nodes.push(RouteNode { road: g(0) as i32 as u16, flag: g(1) != 0.0, a: g(2), b: g(3), scale, speed, edges: Vec::new() });
    }
    let n = route.nodes.len();
    route.nodes.push(RouteNode::default());
    route.nodes.push(RouteNode::default());
    for c in b.children.iter().filter(|c| c.key.eq_ignore_ascii_case("edge")) {
        let f = c.floats();
        let from = f.first().map_or(n, |&v| if v < 0.0 { n } else { v as usize });
        let to = f.get(1).map_or(n + 1, |&v| if v < 0.0 { n + 1 } else { v as usize });
        let weight = f.get(2).copied().unwrap_or(1.0);
        let flag = f.get(3).map_or(-1, |&v| v as i16);
        if let Some(node) = route.nodes.get_mut(from) {
            if node.edges.len() < 8 {
                node.edges.push((weight, flag, to as u16));
            }
        }
    }
    route
}

/// A race prop ("banger"): its type name, position and direction (f1, f2 and the four strings are read and dropped).
#[derive(Clone, Debug, PartialEq)]
pub struct Banger {
    pub name: String,
    pub position: Vec3,
    pub direction: Vec3,
}

impl Banger {
    /// FUN_003D6240's matrix: the identity turned by −atan2(dz, dx) about y (FUN_0023F0F8 → FUN_0023F7B8: x row
    /// (cos a, 0, −sin a), z row (sin a, 0, cos a)), orthonormalised (FUN_002416B0), at the position. So the x row is
    /// the horizontal direction.
    pub fn rows(&self) -> [Vec3; 4] {
        let a = -self.direction.z.atan2(self.direction.x);
        let (s, c) = a.sin_cos();
        [Vec3::new(c, 0.0, -s), Vec3::Y, Vec3::new(s, 0.0, c), self.position]
    }

    /// The pack holding the type (FUN_003939B0 / FUN_00393C80): a `prop_autox` name is in the race's layout pack,
    /// the name less its last three characters (`…_r01a_x` → `…_r01`); a `prop_race` name not yet loaded is its own
    /// pack; any other name must already be loaded (the city library's types; the game waits forever otherwise).
    pub fn pack(&self) -> Option<String> {
        if self.name.contains("prop_autox") {
            Some(self.name[..self.name.len().saturating_sub(3)].to_string())
        } else if self.name.contains("prop_race") {
            Some(self.name.clone())
        } else {
            None
        }
    }
}

/// Reads the line / block structure (`;` starts a comment).
pub fn parse_tree(text: &str) -> Result<Vec<Node>> {
    let mut stack: Vec<Vec<Node>> = vec![Vec::new()];
    for (no, line) in text.lines().enumerate() {
        let line = line.split(';').next().unwrap_or("");
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(&first) = words.first() else { continue };
        match first {
            "{" => {
                if stack.last().is_none_or(|l| l.is_empty()) {
                    bail!("line {}: a block without a key", no + 1);
                }
                stack.push(Vec::new());
            }
            "}" => {
                if stack.len() < 2 {
                    bail!("line {}: unmatched }}", no + 1);
                }
                let children = stack.pop().unwrap();
                stack.last_mut().unwrap().last_mut().unwrap().children = children;
            }
            _ => {
                // `Key { … }` on one line keeps the brace as the start of the block.
                let opens = words.last() == Some(&"{") && words.len() > 1;
                let args = words[1..words.len() - opens as usize].iter().map(|s| s.to_string()).collect();
                stack.last_mut().unwrap().push(Node { key: first.to_string(), args, children: Vec::new() });
                if opens {
                    stack.push(Vec::new());
                }
            }
        }
    }
    if stack.len() != 1 {
        bail!("unclosed block");
    }
    Ok(stack.pop().unwrap())
}

/// The keys of an opponent's `CarAiInfo` block (FUN_003D7910, read when `NumCarAiInfo` ≠ 0), record +0x70..+0x8C.
pub const AI_INFO: [&str; 8] =
    ["TurnConst", "HandbrakeEarlyTime", "HandbrakeSteerMultiplier", "MaxBrakeDeceleration", "SteerScalar", "CarFrictionHandling", "FrictionMultiplier", "SlidingFrictionFactor"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opponent {
    /// `CarType <vp>`.
    pub car: String,
    pub position: Vec3,
    pub direction: Vec3,
    /// `ThrottleLimit` (record +0x0C, default 1).
    pub throttle_limit: f32,
    /// The `CarAiInfo` block (`AI_INFO`'s order, record +0x70..+0x8C): −1 = not given.
    pub ai_info: [f32; 8],
    /// `ModValue` (FUN_004ADD20 on the car's config: +0xDD = the value as a byte); the tune blend fraction
    /// max(0, (s8)value / 100) (0 without the key: the config reset leaves +0xDD = 0xFF, i.e. −1).
    pub upgrade: f32,
    /// The `RubberBand` block (read when `NumUsedRubberBand` ≠ 0), record +0x14..+0x34: −1 = unset (the racer then
    /// takes the defaults DAT_00662828..).
    pub rubber_band: RubberBand,
    /// The opponent's `Route { … }` (record +0x50, FUN_00408050).
    pub route: Route,
    /// Record +1 (racer +0x72): true unless `DisabledAtStart` is 1 or more (the key's integer < 1, or no key); a cop
    /// starts cruising its route when set (FUN_004111B0).
    pub enabled_at_start: bool,
    /// The cop keys (record bytes, each the key's integer ≠ 0, 0 without it; read only when the session's +0x108
    /// network flag is clear, so always offline), handed to the cop path FUN_00411000.
    pub cop: CopKeys,
    /// `UseEarlyStart` (record +0x64, 0 from the record constructor 0x3D11B4; the parser 0x3D7DE4): the racer's start
    /// time +0x7C (copied at 0x4028F8): it is released once the race clock passes it, so −2 starts 2 s before the go.
    pub early_start: f32,
    /// `RamsPlayer` in the `Personality` block (record +0x58 as a signed byte, −1 from the record constructor
    /// FUN_003D1148; FUN_003FC768 copies +0x58.. to the path's +0x1A0..): −2 rams the players (path vt+0x50).
    pub rams_player: i8,
    /// Record +9 (0x3D72A0): no `NonCompetitorAI` key (FUN_00434160 finds it); a cop's (vehicle class 9 / 10,
    /// 0x3D7358) is cleared at the car's load. The vehicle list DAT_0070E584 takes the racers with it set
    /// (FUN_0051B290) and the minimap draws them (vehicle +0x139).
    pub competitor: bool,
}

/// A `.rac` opponent's cop keys (FUN_003D6E88 → FUN_00411000 at 0x4029D4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CopKeys {
    /// `RespawnCop` (record +2 → cop +0x1C4): relocate near a player (FUN_00412CA0) before the 500 m removal.
    pub respawn: bool,
    /// `AttackPlayersOnly` (+3 → +0x1C5): the watch skips the AI racers.
    pub players_only: bool,
    /// The tactic bytes +0x1C6..+0x1C9: `CopBehaveAlongside` (+7), `CopBehaveBlock` (+6), `CopBehaveNudge` (+5),
    /// `CopBehaveRam` (+4).
    pub tactics: [bool; 4],
}

/// A hand-made path between two intersections (FUN_003D17F0): `SourceIntersection` (+0x00), `DestinationIntersection`
/// (+0x04), `numShortcutNodes` (+0x08) lines `x y z width int f f f` (0x20 bytes each).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    pub source: i32,
    pub destination: i32,
    pub nodes: Vec<ShortcutNode>,
}

/// A shortcut node: +0x04 x, +0x08 z (the y is dropped), +0x0C width, +0x00 the int > 0, +0x10 / +0x14 the next two
/// numbers, +0x18 the last · 0.01 (1 below 0.01).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShortcutNode {
    pub x: f32,
    pub z: f32,
    pub width: f32,
    pub flag: bool,
    pub f10: f32,
    pub f14: f32,
    pub scale: f32,
}

/// An opponent route (FUN_00408050, 0x30-byte object): `numWaypoints` nodes (0x58 bytes each) plus a start node
/// (index n, edges from −1) and an end node (n + 1, edges to −1), joined by weighted `edge`s.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    /// `RedoStartCutOnLap` (+0x2C: > 0), `NumOfLaps` (+0x14, default 1; the race's laps replace it, race +0x664).
    pub redo_start_cut: bool,
    pub laps: i32,
    pub nodes: Vec<RouteNode>,
}

/// One route node: `Waypoint <intersection> <flag> a b scale speed`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RouteNode {
    /// +0x00 the intersection (a road index), +0x02 the flag.
    pub road: u16,
    pub flag: bool,
    /// +0x04, +0x08.
    pub a: f32,
    pub b: f32,
    /// +0x0C: the value · 0.01, or 1 below 0.01; +0x10: mph · 0.44704, or 1 below 0.01.
    pub scale: f32,
    pub speed: f32,
    /// +0x18: up to eight (weight, flag (−1 = 0xFFFF), target node) edges.
    pub edges: Vec<(f32, i16, u16)>,
}

impl Route {
    /// The start node (n) and end node (n + 1).
    pub fn start(&self) -> usize {
        self.nodes.len().saturating_sub(2)
    }

    /// FUN_004086A0 (race set-up, 0x3D554C), with more than one lap: the lap's last node is the last of nodes 0..n
    /// with no edges or whose first edge goes to the end; the lap's first the start's first target (node 0 without
    /// one). With `RedoStartCutOnLap` and a start with edges: the shortcuts are the last node's end edge flag then
    /// the start edge's (when the last node ends at the end), else the start edge's alone; otherwise the last node's
    /// end edge flag alone (none when it does not end at the end). Returns (first shortcut, second or −1, the last
    /// node's intersection, the first node's), which FUN_003DB6B0 joins into a new race shortcut (source, destination,
    /// the first's nodes then the second's) whose index the walk takes on a lap change (route +0x08).
    pub fn lap_cut(&self, laps: i32) -> Option<(i16, i16, u16, u16)> {
        if laps <= 1 {
            return None;
        }
        let n = self.start();
        let start = self.nodes.get(n)?;
        let first = self.nodes.get(start.edges.first().map_or(0, |e| e.2 as usize))?;
        let ends = |k: usize| self.nodes[k].edges.first().is_some_and(|e| e.2 as usize == n + 1);
        let last = (0..n).rev().find(|&k| self.nodes[k].edges.is_empty() || ends(k))?;
        let l = &self.nodes[last];
        let (a, b) = if !start.edges.is_empty() && self.redo_start_cut {
            if ends(last) { (l.edges[0].1, start.edges[0].1) } else { (start.edges[0].1, -1) }
        } else if ends(last) {
            (l.edges[0].1, -1)
        } else {
            return None;
        };
        Some((a, b, l.road, first.road))
    }
}

/// `RubberBand { … }` (FUN_003D6E88; record offsets, −1 when absent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RubberBand {
    /// +0x14 `RubberBandMinDist`, +0x18 `RubberBandMaxDist`, +0x1C `RubberBandMinThrottle`.
    pub min_dist: f32,
    pub max_dist: f32,
    pub min_throttle: f32,
    /// +0x20 `RubberBandMinSpeed` (mph · 0.44704).
    pub min_speed: f32,
    /// +0x24 `RubberBandBehindMinDist`, +0x28 `RubberBandBehindMaxDist`, +0x2C `RubberBandBehindMaxThrottle`.
    pub behind_min_dist: f32,
    pub behind_max_dist: f32,
    pub behind_max_throttle: f32,
    /// +0x30 `OutsideTrafficThresholdSpeed`, +0x34 `OutsideTrafficPenalty`.
    pub outside_traffic_speed: f32,
    pub outside_traffic_penalty: f32,
}

impl Default for RubberBand {
    /// FUN_003D1148: all −1.
    fn default() -> Self {
        RubberBand {
            min_dist: -1.0,
            max_dist: -1.0,
            min_throttle: -1.0,
            min_speed: -1.0,
            behind_min_dist: -1.0,
            behind_max_dist: -1.0,
            behind_max_throttle: -1.0,
            outside_traffic_speed: -1.0,
            outside_traffic_penalty: -1.0,
        }
    }
}

/// One `CutScene` / `FinishingCutScene` node (FUN_003D8CC8).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutSceneNode {
    /// `filename <racers> <cutscene>` entries.
    pub files: Vec<(i32, String)>,
    pub pos: Vec3,
    pub end_pos: Vec3,
}

impl CutSceneNode {
    /// FUN_003D8CC8: the first entry whose racer count equals `racers` (none: no cutscene), placed at `Pos` facing
    /// normalize(`EndPos` − `Pos`) (0 for a zero length).
    pub fn pick(&self, racers: i32) -> Option<(&str, Vec3, Vec3)> {
        let (_, name) = self.files.iter().find(|(n, _)| *n == racers)?;
        Some((name.as_str(), self.pos, (self.end_pos - self.pos).normalize_or_zero()))
    }
}

/// One `CameraNode` / `FinishingCameraNode` (`NumPreRaceCameras`, FUN_003D8EE0 → FUN_003D9000): `PosDir`, whether
/// `ExpectNumRacers` is present, and the `NumAnimations` entries `<anim> <racers> [Transform]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CameraNode {
    pub position: Vec3,
    pub direction: Vec3,
    pub expect_racers: bool,
    pub anims: Vec<(String, i32, bool)>,
}

impl CameraNode {
    /// FUN_003D9000: with `ExpectNumRacers`, every entry whose racer count equals the race's is stored (the last one
    /// wins) through FUN_003E0118 with the normalised direction; without it no entry matches (the count read is 0).
    pub fn pick(&self, racers: i32) -> Option<&(String, i32, bool)> {
        if !self.expect_racers {
            return None;
        }
        self.anims.iter().filter(|a| a.1 == racers).last()
    }
}

/// The powerup names of `NumPowerUpTypes` (0x622F28, FUN_005530A8), in their bit order.
pub const POWERUP_NAMES: [&str; 15] = [
    "Nitro", "Ice", "ReverseSteer", "SwapPosition", "StealthMode", "Disrupter", "Shield", "Quad", "Bouncy", "Go", "Stop", "Teleport", "Decoy", "Guns", "Missile",
];

/// One `PowerUp` record (FUN_00552DF0 → FUN_00552EA0 / FUN_005530A8, 0x4C bytes in the race's powerup list +0x80;
/// defaults FUN_00551D88).
#[derive(Clone, Debug, PartialEq)]
pub struct PowerUp {
    /// `Position` (+0x1C).
    pub position: Vec3,
    /// `Radius a b`: a → +0x34 (default 1), b → +0x2C with b² at +0x30 (default 2).
    pub radius: f32,
    pub radius2: f32,
    /// `Height` (+0x28).
    pub height: f32,
    /// `PickupType` (+0): 0 `Powerup`, 1 `Flag`, 2 `FlagReturn`, 3 `Respawn` (0x622FB8; another word hangs the reader).
    pub kind: u8,
    /// `ResetOnLap` (+4, default 1), `MysteryPowerUp` (+6), `DisableInAIGame` (+7): > 0.
    pub reset_on_lap: bool,
    pub mystery: bool,
    pub disable_in_ai: bool,
    /// `SpawnInterval` (+8, default −1).
    pub spawn_interval: f32,
    /// `NumPowerUpTypes` names as bits of +0x38 (15 types, +0x3E): each name's index, except `Decoy` (12) → bit 1,
    /// `Bouncy` (8) → bit 11 and `SwapPosition` (3), which clears bit 3.
    pub types: u16,
}

impl Default for PowerUp {
    fn default() -> PowerUp {
        PowerUp { position: Vec3::ZERO, radius: 1.0, radius2: 2.0, height: 0.0, kind: 0, reset_on_lap: true, mystery: false, disable_in_ai: false, spawn_interval: -1.0, types: 0 }
    }
}

fn powerup(n: &Node) -> Option<PowerUp> {
    let mut p = PowerUp::default();
    let num = |k: &str| n.child(k).and_then(|c| c.args.first()).and_then(|v| v.parse::<f32>().ok());
    if let Some(c) = n.child("Position") {
        if let [x, y, z, ..] = c.floats()[..] {
            p.position = Vec3::new(x, y, z);
        }
    }
    if let Some(c) = n.child("Radius") {
        let f = c.floats();
        p.radius = f.first().copied().unwrap_or(p.radius);
        p.radius2 = f.get(1).copied().unwrap_or(p.radius2);
    }
    p.height = num("Height").unwrap_or(0.0);
    let kind = n.child("PickupType").and_then(|c| c.args.first())?;
    p.kind = ["Powerup", "Flag", "FlagReturn", "Respawn"].iter().position(|k| k.eq_ignore_ascii_case(kind))? as u8;
    p.reset_on_lap = num("ResetOnLap").is_none_or(|v| v > 0.0);
    p.mystery = num("MysteryPowerUp").is_some_and(|v| v > 0.0);
    p.disable_in_ai = num("DisableInAIGame").is_some_and(|v| v > 0.0);
    p.spawn_interval = num("SpawnInterval").unwrap_or(-1.0);
    if let Some(t) = n.child("NumPowerUpTypes") {
        for c in &t.children {
            let Some(i) = POWERUP_NAMES.iter().position(|k| k.eq_ignore_ascii_case(&c.key)) else { continue };
            match i {
                12 => p.types |= 1 << 1,
                8 => p.types |= 1 << 11,
                3 => p.types &= !(1 << 3),
                _ => p.types |= 1 << i,
            }
        }
    }
    Some(p)
}

/// The race reset's `FollowMaxDistance` (0x3D27D0: 200.0 into race +0x688; `FollowCountdown` +0x68C gets 5.0).
pub const FOLLOW_MAX_DISTANCE: f32 = 200.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Race {
    /// `numBangers n` + n lines `<prop type> x y z dx dy dz f1 f2 "" "" "" ""` (FUN_003D6240, race +0x71C the count).
    pub bangers: Vec<Banger>,
    pub race_type: String,
    pub laps: Option<i32>,
    /// `RaceStartTime` (race +0x668): each racer's starting time (+8) in timed races.
    pub start_time: f32,
    /// `FollowMaxDistance` (race +0x688; the race reset writes 200 at 0x3D27D0 / 0x3D3D14, `FOLLOW_MAX_DISTANCE`):
    /// a follow race's range (the hookman driver's +0x1DC = its square, FUN_003E8A64).
    pub follow_max_distance: Option<f32>,
    /// `RaceDensity a b` (FUN_003D49D0): a the traffic percent (race +0x66C = a / 100), b zero for no pedestrians
    /// (race +0x670); `mc3::traffic::race_density`.
    pub density: Option<[f32; 2]>,
    /// `AmbientRoads { n × (road value) }` (FUN_003D87D0): a road's own traffic density, in percent.
    pub ambient_roads: Vec<(u16, f32)>,
    /// `ClosedRoads { n × road }` (FUN_003D89A0): roads without traffic. Both number the graph's roads (FUN_005017E8).
    pub closed_roads: Vec<u16>,
    /// `BeforeCountDownLength` / `CountDownLength` (race state +0x18 / +0x1C; FUN_003D3A68 defaults 0.5 / 3.0).
    pub before_countdown: Option<f32>,
    pub countdown: Option<f32>,
    /// `DontShowCountdown` present (race state +0x24 = 0): no 3 / 2 / 1 splashes.
    pub dont_show_countdown: bool,
    /// `CameraTransition` (race +0x740): 0 `EndOfPreRaceCamera` (default), 1 `CountDownStart`, 2 `Go`.
    pub camera_transition: u8,
    /// `PlayerPosDir`: position and direction.
    pub player: Option<(Vec3, Vec3)>,
    /// `Checkpoint x y z a b c d …`: the seven numbers.
    pub checkpoints: Vec<[f32; 7]>,
    /// Each checkpoint's `Arrow e` value (+0x128; every shipped checkpoint has one, 0 for the port when absent).
    pub checkpoint_arrow: Vec<f32>,
    /// Each checkpoint's `RespawnAllowed n` (+0x131, default 1; no shipped race sets it).
    pub checkpoint_respawn: Vec<bool>,
    /// Each checkpoint's `Type Normal|Different` (+0x130: 1 = Different; the map draws its icon on
    /// DifferentHeightBkgColor).
    pub checkpoint_different: Vec<bool>,
    pub opponents: Vec<Opponent>,
    /// `NumShortcut` + `Shortcut { … }` (FUN_003D8288; race +0x4C, 0x18 bytes each).
    pub shortcuts: Vec<Shortcut>,
    /// `CutSceneList`: the `CutScene` (intro) and `FinishingCutScene` (outro) nodes.
    pub intro: Option<CutSceneNode>,
    pub outro: Option<CutSceneNode>,
    /// `FinishingGrid n { RacerData x y z dx dy dz … }` (FUN_003D9220, race +0x714 count / +0x718 entries): the racers'
    /// places for the race end (FUN_003DD5F0), position and direction.
    pub finishing_grid: Vec<(Vec3, Vec3)>,
    /// `NumPowerUps n` + n `PowerUp` records (FUN_005525C0). The game keeps a `Powerup` (kind 0) record only when the
    /// session's power-ups option (+0x1C) is on; all are kept here.
    pub powerups: Vec<PowerUp>,
    /// `NumPreRaceCameras`: the `CameraNode` (race +0x694) and `FinishingCameraNode` (+0x6D4, direction negated).
    pub pre_race_camera: Option<CameraNode>,
    pub finishing_camera: Option<CameraNode>,
    /// `numAutoCopNodes` + `CopImmune x y z radius` (FUN_003D9E78; race +0x44 / +0x48, registered by FUN_004019F8 in
    /// the list DAT_00714240): circles where FUN_00401A38 refuses to place a relocated cop (centre, radius).
    pub cop_immune: Vec<(Vec3, f32)>,
    /// `numControlledAmbients` + `ControlledAmbient { … }` (FUN_003D65D8; race +0x720, 0xB8-byte records, count
    /// +0x724; skipped in a network session, FUN_004B7218). The traffic manager adds each as a scripted car
    /// (FUN_0021A678 → FUN_00219A38).
    pub controlled_ambients: Vec<ControlledAmbient>,
    /// `numControlledTrains` + `ControlledTrain { … }` (FUN_003D6970; race +0x728, 0x1C-byte records, count +0x72C):
    /// city trains the race's kind-12 trigger events place (race.md "Controlled trains").
    pub controlled_trains: Vec<ControlledTrain>,
    /// `NumTriggers n` + n `Trigger { … }` (FUN_005A59B8 → FUN_005A4790 into the trigger manager's list +0x08, race
    /// +0x5C): tested against the racers each frame.
    pub triggers: Vec<Trigger>,
    /// `NumTimerTriggers n` + n `Trigger { … }` (FUN_005A5AF8, list +0x10): fired when the race resets.
    pub timer_triggers: Vec<Trigger>,
}

/// A trigger's shape (FUN_005A4790: `Line` FUN_005A48B8, `Circle` FUN_005A4928, `Timer` FUN_005A49B0).
#[derive(Clone, Debug, PartialEq)]
pub enum TriggerShape {
    /// `Line ax ay az bx by bz flag` (FUN_005A5118: +0x38, +0x44, +0x50 = flag ≠ 0, the one-way test).
    Line { a: Vec3, b: Vec3, one_way: bool },
    /// `Circle x y z r` (FUN_005A6570: centre +0x3C, radius +0x38).
    Circle { centre: Vec3, radius: f32 },
    /// `Timer t` (FUN_005A67A0: +0x38, read by nothing else).
    Timer(f32),
}

/// One `Event kind index mode delay f2 f3` (FUN_005A4E28 → the event object FUN_005A4B18; race.md "Triggers").
#[derive(Clone, Debug, PartialEq)]
pub struct TriggerEvent {
    pub kind: i32,
    /// The second integer: for kind 10 the controlled ambient's index.
    pub index: i32,
    /// The third integer (event +0x00).
    pub mode: i32,
    /// The first float (event +0x04): the time after the trigger fires (after the race clock for a timer trigger).
    pub delay: f32,
    pub f2: f32,
    pub f3: f32,
}

/// One `Trigger { … }` (the trigger base FUN_005A34C0; its parse vt+0x2C FUN_005A3740).
#[derive(Clone, Debug, PartialEq)]
pub struct Trigger {
    pub shape: TriggerShape,
    /// `TriggerBy { PlayerTriggered p OpponentTriggered o [ResetProp r] }` (FUN_005A37E0): +0x11 = p > 0 (default
    /// true), +0x14 = o as written (default −2: no opponent; −1 any; the session maps o ≥ 0 to its racer index, or −2
    /// when that opponent is absent), +0x18 = r (−1 without it).
    pub player: bool,
    pub opponent: i32,
    pub reset_prop: i32,
    /// `Randomness f MinTriggered a MaxTriggered b` (FUN_005A3AF8): +0x1C (default 1), +0x20 / +0x24 (default −1).
    pub randomness: f32,
    pub min: i32,
    pub max: i32,
    pub events: Vec<TriggerEvent>,
    /// `LapsActive { n l… }` (FUN_005A3908, +0x30 bytes): parsed, read by nothing else.
    pub laps_active: Vec<u8>,
}

fn trigger(n: &Node) -> Option<Trigger> {
    let mut t = Trigger { shape: TriggerShape::Timer(0.0), player: true, opponent: -2, reset_prop: -1, randomness: 1.0, min: -1, max: -1, events: Vec::new(), laps_active: Vec::new() };
    let mut shape = None;
    let int = |w: &[String], k: &str| w.iter().position(|x| x.eq_ignore_ascii_case(k)).and_then(|i| w.get(i + 1)).and_then(|v| v.parse::<f32>().ok()).map(|v| v as i32);
    for c in &n.children {
        let f = c.floats();
        match c.key.as_str() {
            "Line" if f.len() >= 7 => shape = Some(TriggerShape::Line { a: Vec3::new(f[0], f[1], f[2]), b: Vec3::new(f[3], f[4], f[5]), one_way: f[6] as i32 != 0 }),
            "Circle" if f.len() >= 4 => shape = Some(TriggerShape::Circle { centre: Vec3::new(f[0], f[1], f[2]), radius: f[3] }),
            "Timer" if !f.is_empty() => shape = Some(TriggerShape::Timer(f[0])),
            "TriggerBy" => {
                for l in &c.children {
                    let mut w = vec![l.key.clone()];
                    w.extend(l.args.iter().cloned());
                    if let Some(p) = int(&w, "PlayerTriggered") {
                        t.player = p > 0;
                    }
                    if let Some(o) = int(&w, "OpponentTriggered") {
                        t.opponent = o;
                    }
                    if let Some(r) = int(&w, "ResetProp") {
                        t.reset_prop = r;
                    }
                }
            }
            "Randomness" => {
                let mut w = vec![c.key.clone()];
                w.extend(c.args.iter().cloned());
                t.randomness = f.first().copied().unwrap_or(1.0);
                t.min = int(&w, "MinTriggered").unwrap_or(-1);
                t.max = int(&w, "MaxTriggered").unwrap_or(-1);
            }
            "Event" if f.len() >= 6 => t.events.push(TriggerEvent { kind: f[0] as i32, index: f[1] as i32, mode: f[2] as i32, delay: f[3], f2: f[4], f3: f[5] }),
            "LapsActive" => {
                let v: Vec<u8> = c.children.iter().flat_map(|l| std::iter::once(&l.key).chain(&l.args)).filter_map(|x| x.parse::<f32>().ok()).map(|x| x as i32 as u8).collect();
                t.laps_active = v.get(1..).unwrap_or_default().iter().take(v.first().copied().unwrap_or(0) as usize).copied().collect();
            }
            _ => {}
        }
    }
    t.shape = shape?;
    Some(t)
}

/// How a controlled ambient follows its nodes (`MotionPathType`, FUN_003D0F38 → record +0xB0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionPath {
    /// `StartToEndPath` (0; every shipped record).
    #[default]
    StartToEnd,
    /// `LoopPath` (1).
    Loop,
    /// `ToAndFroPath` (2).
    ToAndFro,
}

/// One `ControlledTrain` (constructor FUN_003EE880, reader FUN_003EE8F0, `Properties` FUN_003EE9B8): `PosDir` and the
/// speed (+0x14, default 20).
#[derive(Clone, Debug, PartialEq)]
pub struct ControlledTrain {
    pub position: Vec3,
    pub direction: Vec3,
    pub speed: f32,
}

fn controlled_train(n: &Node) -> ControlledTrain {
    let mut t = ControlledTrain { position: Vec3::ZERO, direction: Vec3::ZERO, speed: 20.0 };
    for c in &n.children {
        match c.key.as_str() {
            "PosDir" => (t.position, t.direction) = c.vec3s().unwrap_or_default(),
            "Properties" => t.speed = c.floats().first().copied().unwrap_or(t.speed),
            _ => {}
        }
    }
    t
}

/// One `ControlledAmbient` (reader FUN_003D04F0, `Properties` FUN_003D06B8, nodes FUN_003D0868; race.md).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlledAmbient {
    /// `PosDir` (record +0x00 / +0x0C).
    pub position: Vec3,
    pub direction: Vec3,
    /// `Properties <va vehicle>` (+0x18, 100 bytes).
    pub vehicle: String,
    /// The next two integers (> 0): FUN_0021B1C8 replaces the name with a density row from the `Large` / `Small` ranges
    /// (race.md "Controlled ambients", `traffic::registered_vehicle`).
    pub register: [bool; 2],
    /// The third and fourth integers (> 0): +0x7C (with `Wrecked` / `Parked` / `OnFire`, the car stays where it is,
    /// FUN_00230268) and +0x7D (the slot state machine FUN_00230330 holds the car in state 2 until it is started,
    /// FUN_002304C8, instead of going on to state 3).
    pub hold_still: bool,
    pub wait_for_start: bool,
    /// The two floats (+0x88 / +0x8C).
    pub f88: f32,
    pub f8c: f32,
    /// The fifth integer (> 0, +0x7E; the constructor's default is 1).
    pub flag_7e: bool,
    pub motion_path: MotionPath,
    /// `Wrecked` (+0x81: the scripted slot's reset FUN_00230440 disables the car, FUN_0022A838: +0x157 = 127, which
    /// turns its hazards on, FUN_00226BD0), `Parked` (+0x82), `OnFire` (+0x83), `pedAvoidance` (+0x84).
    pub wrecked: bool,
    pub parked: bool,
    pub on_fire: bool,
    pub ped_avoidance: bool,
    /// `NumAmbientPathNode n` + n lines `x y z dx dy dz f` (+0xA0 positions, +0xA8 directions, +0x98 the floats);
    /// with `HasPathHeightOffset` each line also carries `HeightOffset h` (+0x90). A single node takes `PosDir`.
    pub nodes: Vec<AmbientPathNode>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AmbientPathNode {
    pub position: Vec3,
    pub direction: Vec3,
    pub value: f32,
    pub height_offset: Option<f32>,
}

impl ControlledAmbient {
    /// FUN_00230268: the car does not drive its path (state 6 → 9 instead of 7).
    pub fn stays_still(&self) -> bool {
        self.hold_still || self.parked || self.on_fire || self.wrecked
    }
}

fn controlled_ambient(n: &Node) -> ControlledAmbient {
    let mut a = ControlledAmbient { flag_7e: true, ..Default::default() };
    for c in &n.children {
        match c.key.as_str() {
            "PosDir" => (a.position, a.direction) = c.vec3s().unwrap_or_default(),
            "Properties" => {
                let w = &c.args;
                a.vehicle = w.first().cloned().unwrap_or_default();
                let int = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).is_some_and(|v| v as i32 > 0);
                let float = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                a.register = [int(1), int(2)];
                a.hold_still = int(3);
                a.wait_for_start = int(4);
                a.f88 = float(5);
                a.f8c = float(6);
                a.flag_7e = int(7);
                let rest = w.get(8..).unwrap_or_default();
                let has = |k: &str| rest.iter().any(|t| t.eq_ignore_ascii_case(k));
                if rest.first().is_some_and(|t| t.eq_ignore_ascii_case("MotionPathType")) {
                    a.motion_path = match rest.get(1).map(String::as_str) {
                        Some("LoopPath") => MotionPath::Loop,
                        Some("ToAndFroPath") => MotionPath::ToAndFro,
                        _ => MotionPath::StartToEnd,
                    };
                }
                (a.wrecked, a.parked, a.on_fire, a.ped_avoidance) = (has("Wrecked"), has("Parked"), has("OnFire"), has("pedAvoidance"));
            }
            k if k.parse::<f32>().is_ok() => {
                let mut f = vec![k.parse::<f32>().unwrap_or(0.0)];
                f.extend(c.args.iter().take(6).filter_map(|v| v.parse::<f32>().ok()));
                let g = |i: usize| f.get(i).copied().unwrap_or(0.0);
                let height_offset = c.args.iter().position(|t| t == "HeightOffset").and_then(|i| c.args.get(i + 1)).and_then(|v| v.parse().ok());
                a.nodes.push(AmbientPathNode { position: Vec3::new(g(0), g(1), g(2)), direction: Vec3::new(g(3), g(4), g(5)), value: g(6), height_offset });
            }
            _ => {}
        }
    }
    // FUN_003D04F0: with exactly one node, PosDir replaces it.
    if let [node] = &mut a.nodes[..] {
        (node.position, node.direction) = (a.position, a.direction);
    }
    a
}

impl Race {
    /// The reset point the race start writes (FUN_003D49D0): the `PlayerPosDir` position and heading
    /// atan2(−dx, −dz) (FUN_0041CC00).
    pub fn start(&self) -> Option<(Vec3, f32)> {
        self.player.map(|(p, d)| (p, (-d.x).atan2(-d.z)))
    }

    /// FUN_003DD5F0's place for racer `i` on the `FinishingGrid`: the entry's position and the heading FUN_0023FB18
    /// ("zxy") takes from the frame FUN_003D9220 builds (z = −direction, y up): atan2(−dx, −dz). None past the grid.
    pub fn finish_spot(&self, i: usize) -> Option<(Vec3, f32)> {
        self.finishing_grid.get(i).map(|&(p, d)| (p, (-d.x).atan2(-d.z)))
    }
}

fn cutscene_node(n: &Node) -> CutSceneNode {
    let mut out = CutSceneNode::default();
    for c in &n.children {
        let f = c.floats();
        match c.key.as_str() {
            "filename" if c.args.len() >= 2 => {
                if let Ok(r) = c.args[0].parse() {
                    out.files.push((r, c.args[1].clone()));
                }
            }
            "Pos" if f.len() >= 3 => out.pos = Vec3::new(f[0], f[1], f[2]),
            "EndPos" if f.len() >= 3 => out.end_pos = Vec3::new(f[0], f[1], f[2]),
            _ => {}
        }
    }
    out
}

pub fn parse(text: &str) -> Result<Race> {
    let tree = parse_tree(text)?;
    let mut race = Race::default();
    // The trigger counts: the next n `Trigger` blocks go in that list (FUN_005A4790 reads exactly n).
    let mut pending: (bool, usize) = (false, 0);
    let mut bangers = 0usize;
    for n in &tree {
        if 0 < bangers {
            bangers -= 1;
            if let Some((position, direction)) = n.vec3s() {
                race.bangers.push(Banger { name: n.key.clone(), position, direction });
            }
            continue;
        }
        match n.key.to_ascii_lowercase().as_str() {
            "numbangers" => bangers = n.floats().first().map_or(0, |&v| v.max(0.0) as usize),
            "numtriggers" | "numtimertriggers" => {
                pending = (n.key.eq_ignore_ascii_case("NumTimerTriggers"), n.floats().first().map_or(0, |&v| v.max(0.0) as usize));
            }
            "trigger" if pending.1 > 0 => {
                pending.1 -= 1;
                if let Some(t) = trigger(n) {
                    if pending.0 { race.timer_triggers.push(t) } else { race.triggers.push(t) }
                }
            }
            "racetype" => race.race_type = n.args.first().cloned().unwrap_or_default(),
            "racedensity" => {
                let f = |i: usize| n.args.get(i).and_then(|a| a.parse().ok()).unwrap_or(0.0);
                race.density = Some([f(0), f(1)]);
            }
            "ambientroads" => race.ambient_roads.extend(n.children.iter().filter_map(|c| Some((c.key.parse().ok()?, *c.floats().first()?)))),
            "closedroads" => race.closed_roads.extend(n.children.iter().filter_map(|c| c.key.parse::<u16>().ok())),
            "followmaxdistance" => race.follow_max_distance = n.args.first().and_then(|a| a.parse().ok()),
            "racestarttime" => race.start_time = n.args.first().and_then(|a| a.parse().ok()).unwrap_or(0.0),
            "numoflaps" => race.laps = n.args.first().and_then(|a| a.parse().ok()),
            "beforecountdownlength" => race.before_countdown = n.args.first().and_then(|a| a.parse().ok()),
            "countdownlength" => race.countdown = n.args.first().and_then(|a| a.parse().ok()),
            "dontshowcountdown" => race.dont_show_countdown = true,
            "cameratransition" => {
                race.camera_transition = match n.args.first().map(String::as_str) {
                    Some("CountDownStart") => 1,
                    Some("Go") => 2,
                    _ => 0,
                }
            }
            "playerposdir" => race.player = n.vec3s(),
            "controlledambient" => race.controlled_ambients.push(controlled_ambient(n)),
            "controlledtrain" => race.controlled_trains.push(controlled_train(n)),
            "copimmune" => {
                let f = n.floats();
                if f.len() >= 4 {
                    race.cop_immune.push((Vec3::new(f[0], f[1], f[2]), f[3]));
                }
            }
            "checkpoint" => {
                let f = n.floats();
                if f.len() >= 7 {
                    race.checkpoints.push(f[..7].try_into().unwrap());
                    let arrow = n.args.iter().position(|w| w.eq_ignore_ascii_case("Arrow")).and_then(|k| n.args.get(k + 1)).and_then(|v| v.parse::<f32>().ok());
                    race.checkpoint_arrow.push(arrow.unwrap_or(0.0));
                    let flag = n.args.iter().position(|w| w == "RespawnAllowed").and_then(|k| n.args.get(k + 1)).and_then(|v| v.parse::<i32>().ok());
                    race.checkpoint_respawn.push(flag.is_none_or(|v| v != 0));
                    let ty = n.args.iter().position(|w| w == "Type").and_then(|k| n.args.get(k + 1));
                    race.checkpoint_different.push(ty.is_some_and(|t| t.eq_ignore_ascii_case("Different")));
                }
            }
            "opponent" => {
                let car = n.child("CarType").and_then(|c| c.args.first().cloned()).unwrap_or_default();
                let (position, direction) = n.child("PosDir").and_then(Node::vec3s).unwrap_or_default();
                let num = |c: &Node| c.floats().first().copied();
                let throttle_limit = n.child("ThrottleLimit").and_then(num).unwrap_or(1.0);
                let upgrade = n.child("ModValue").and_then(num).map_or(0.0, |v| ((v as i32 as u8 as i8) as f32 / 100.0).max(0.0));
                let mut rubber_band = RubberBand::default();
                if n.child("NumUsedRubberBand").and_then(num).is_some_and(|v| v != 0.0) {
                    if let Some(b) = n.child("RubberBand") {
                        let get = |k: &str| b.child(k).and_then(num);
                        let set = |slot: &mut f32, k: &str| {
                            if let Some(v) = get(k) {
                                *slot = v;
                            }
                        };
                        set(&mut rubber_band.min_dist, "RubberBandMinDist");
                        set(&mut rubber_band.max_dist, "RubberBandMaxDist");
                        set(&mut rubber_band.min_throttle, "RubberBandMinThrottle");
                        set(&mut rubber_band.behind_max_throttle, "RubberBandBehindMaxThrottle");
                        if let Some(v) = get("RubberBandMinSpeed") {
                            rubber_band.min_speed = v * 0.44704;
                        }
                        set(&mut rubber_band.behind_min_dist, "RubberBandBehindMinDist");
                        set(&mut rubber_band.behind_max_dist, "RubberBandBehindMaxDist");
                        set(&mut rubber_band.outside_traffic_speed, "OutsideTrafficThresholdSpeed");
                        set(&mut rubber_band.outside_traffic_penalty, "OutsideTrafficPenalty");
                    }
                }
                let route = n.child("Route").map(parse_route).unwrap_or_default();
                let on = |k: &str| n.child(k).and_then(num).is_some_and(|v| v as i32 != 0);
                let cop = CopKeys {
                    respawn: on("RespawnCop"),
                    players_only: on("AttackPlayersOnly"),
                    tactics: [on("CopBehaveAlongside"), on("CopBehaveBlock"), on("CopBehaveNudge"), on("CopBehaveRam")],
                };
                // The `Personality { … }` block (FUN_003D7B30) holds the personality bytes and `UseEarlyStart`.
                let personality = |k: &str| n.child("Personality").and_then(|p| p.child(k)).and_then(num);
                let early_start = personality("UseEarlyStart").unwrap_or(0.0);
                let rams_player = personality("RamsPlayer").map_or(-1, |v| v as i32 as i8);
                let enabled_at_start = n.child("DisabledAtStart").and_then(num).is_none_or(|v| (v as i32) < 1);
                let competitor = n.child("NonCompetitorAI").is_none();
                let ai_info = AI_INFO.map(|k| n.child("CarAiInfo").and_then(|b| b.child(k)).and_then(num).unwrap_or(-1.0));
                race.opponents.push(Opponent { car, position, direction, throttle_limit, ai_info, upgrade, rubber_band, route, cop, enabled_at_start, early_start, rams_player, competitor });
            }
            "shortcut" => {
                let int = |k: &str| n.child(k).and_then(|c| c.args.first()).and_then(|v| v.parse::<f32>().ok()).map_or(-1, |v| v as i32);
                let nodes = n
                    .children
                    .iter()
                    .filter(|c| c.key.parse::<f32>().is_ok())
                    .map(|c| {
                        let mut f = vec![c.key.parse::<f32>().unwrap_or(0.0)];
                        f.extend(c.floats());
                        let g = |i: usize| f.get(i).copied().unwrap_or(0.0);
                        let scale = if g(7) * 0.01 < 0.01 { 1.0 } else { g(7) * 0.01 };
                        ShortcutNode { x: g(0), z: g(2), width: g(3), flag: g(4) > 0.0, f10: g(5), f14: g(6), scale }
                    })
                    .collect();
                race.shortcuts.push(Shortcut { source: int("SourceIntersection"), destination: int("DestinationIntersection"), nodes });
            }
            "cameranode" | "finishingcameranode" => {
                let mut node = CameraNode::default();
                for c in &n.children {
                    match c.key.as_str() {
                        "PosDir" => (node.position, node.direction) = c.vec3s().unwrap_or_default(),
                        "ExpectNumRacers" => node.expect_racers = true,
                        "NumAnimations" => {
                            for a in &c.children {
                                let racers = a.args.first().and_then(|r| r.parse().ok()).unwrap_or(0);
                                let transform = a.args.iter().any(|w| w == "Transform");
                                node.anims.push((a.key.clone(), racers, transform));
                            }
                        }
                        _ => {}
                    }
                }
                if n.key.eq_ignore_ascii_case("CameraNode") {
                    race.pre_race_camera = Some(node);
                } else {
                    node.direction = -node.direction;
                    race.finishing_camera = Some(node);
                }
            }
            "numpowerups" => {
                let count: usize = n.args.first().and_then(|a| a.parse().ok()).unwrap_or(0);
                race.powerups = tree.iter().filter(|c| c.key.eq_ignore_ascii_case("PowerUp")).take(count).filter_map(powerup).collect();
            }
            "finishinggrid" => {
                let count: usize = n.args.first().and_then(|a| a.parse().ok()).unwrap_or(0);
                race.finishing_grid = n
                    .children
                    .iter()
                    .filter(|c| c.key.eq_ignore_ascii_case("RacerData"))
                    .map(|c| c.floats())
                    .filter(|f| f.len() >= 6)
                    .map(|f| (Vec3::new(f[0], f[1], f[2]), Vec3::new(f[3], f[4], f[5])))
                    .take(count)
                    .collect();
            }
            "cutscenelist" => {
                for c in &n.children {
                    match c.key.as_str() {
                        "CutScene" => race.intro = Some(cutscene_node(c)),
                        "FinishingCutScene" => race.outro = Some(cutscene_node(c)),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(race)
}

/// FUN_003D8A88 in a one-player game: the joined local players (DAT_00619B10 +0x4C = 1 from the front end's
/// FUN_00321778; the player's byte +0x13A, 1 there, is cleared by press start FUN_001B2480) plus each of the race's
/// +0x18 opponents whose car is not of vehicle class 9 (`copcar`) or is unknown. The opponent parser FUN_003D6E88
/// sets +0x18 = 0 for autocross, so those races count the player alone.
pub fn racer_count(race: &Race, class_of: impl Fn(&str) -> Option<usize>) -> i32 {
    if race.race_type.eq_ignore_ascii_case("autocross") {
        return 1;
    }
    1 + race.opponents.iter().filter(|o| class_of(&o.car.to_ascii_lowercase()) != Some(9)).count() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lap_cuts_of_the_shipped_races() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/race");
        let mut stack = vec![root];
        let (mut cuts, mut negative, mut redo) = (0, 0, 0);
        while let Some(d) = stack.pop() {
            for e in crate::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.dir_on_disk() {
                    stack.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rac") {
                    continue;
                }
                let Ok(r) = parse(&crate::overlay::read_to_string(&p).unwrap_or_default()) else { continue };
                for o in &r.opponents {
                    if let Some((a, b, ..)) = o.route.lap_cut(r.laps.unwrap_or(1)) {
                        cuts += 1;
                        redo += o.route.redo_start_cut as usize;
                        if a < 0 {
                            negative += 1;
                            eprintln!("{}: first shortcut −1 (b {b}, redo {})", p.display(), o.route.redo_start_cut);
                        }
                    }
                }
            }
        }
        eprintln!("lap cuts {cuts}, with redo {redo}, first shortcut −1: {negative}");
    }

    #[test]
    fn powerups_of_the_shipped_races() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/race");
        let mut stack = vec![root];
        let (mut declared, mut parsed, mut kinds) = (0, 0, [0usize; 4]);
        while let Some(d) = stack.pop() {
            for e in crate::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.dir_on_disk() {
                    stack.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rac") {
                    continue;
                }
                let text = crate::overlay::read_to_string(&p).unwrap_or_default();
                let Ok(r) = parse(&text) else { continue };
                declared += text.lines().filter_map(|l| l.trim().strip_prefix("NumPowerUps ")).filter_map(|v| v.trim().parse::<usize>().ok()).sum::<usize>();
                parsed += r.powerups.len();
                for p in &r.powerups {
                    kinds[p.kind as usize] += 1;
                }
            }
        }
        eprintln!("powerups: {parsed} of {declared} declared, kinds {kinds:?}");
        assert_eq!(parsed, declared);
    }

    #[test]
    fn controlled_ambients() {
        let r = parse("numControlledAmbients 2
ControlledAmbient
{
	PosDir 60.8 4.45 -535.0  0.14 0 0.99
	Properties va_civic_sh 0  1  1  0  0.000000  0.000000  1  MotionPathType  StartToEndPath Wrecked
	NumAmbientPathNode 1
	60.0 4.0 -535.0  0 0 1  1.000000
}
ControlledAmbient
{
	PosDir -394.8 7 512.2  0.707107 0 -0.707107
	Properties va_civic_sh 0  1  0  1  8.500000  0.000000  1  MotionPathType  LoopPath  Parked pedAvoidance
	NumAmbientPathNode 2
	-394.8 7 512.2  0.707107 0 -0.707107  1.0
	-380.0 7 500.0  0 0 1  2.0
}
").unwrap();
        let [a, b] = &r.controlled_ambients[..] else { panic!("{:?}", r.controlled_ambients) };
        assert_eq!((a.vehicle.as_str(), a.register, a.hold_still, a.wait_for_start, a.wrecked, a.parked), ("va_civic_sh", [false, true], true, false, true, false));
        assert_eq!((a.nodes.len(), a.nodes[0].position, a.nodes[0].direction), (1, Vec3::new(60.8, 4.45, -535.0), Vec3::new(0.14, 0.0, 0.99)));
        assert!(a.stays_still());
        assert_eq!((b.wait_for_start, b.f88, b.motion_path, b.parked, b.ped_avoidance, b.wrecked), (true, 8.5, MotionPath::Loop, true, true, false));
        assert_eq!((b.nodes.len(), b.nodes[1].position, b.nodes[1].value), (2, Vec3::new(-380.0, 7.0, 500.0), 2.0));
    }

    #[test]
    fn triggers() {
        let r = parse("NumTimerTriggers 1
Trigger
{
	Timer 0.000000
	Randomness 0.400000 MinTriggered -1 MaxTriggered -1
	NumTriggerEvent 1
	Event 10 0 -1 -3.000000 -111 -222
	LapsActive
	{
		1  1
	}
}
NumTriggers 2
Trigger
{
	Line 556.104187	0.000000	-67.714439  556.104187	0.000000	-138.479858  1
	TriggerBy
	{
		PlayerTriggered 0  OpponentTriggered  3  ResetProp -2
	}
	Randomness 1.000000 MinTriggered 1 MaxTriggered 2
	NumTriggerEvent 2
	Event 16  0  4  0.000000  -111  -222
	Event 22  77  0  -3.000000  260  -1
	LapsActive
	{
		2  1 2
	}
}
Trigger
{
	Circle 743.285706	0.149414	-749.911865  8.000000
	TriggerBy
	{
		PlayerTriggered 1  OpponentTriggered  -2
	}
	Randomness 0.5 MinTriggered -1 MaxTriggered -1
	NumTriggerEvent 0
}
").unwrap();
        let [t] = &r.timer_triggers[..] else { panic!("{:?}", r.timer_triggers) };
        assert_eq!((&t.shape, t.player, t.opponent, t.reset_prop, t.randomness, t.laps_active.as_slice()), (&TriggerShape::Timer(0.0), true, -2, -1, 0.4, &[1u8][..]));
        assert_eq!(t.events, vec![TriggerEvent { kind: 10, index: 0, mode: -1, delay: -3.0, f2: -111.0, f3: -222.0 }]);
        let [l, c] = &r.triggers[..] else { panic!("{:?}", r.triggers) };
        assert!(matches!(l.shape, TriggerShape::Line { one_way: true, .. }));
        assert_eq!((l.player, l.opponent, l.reset_prop, l.min, l.max, l.events.len(), l.laps_active.as_slice()), (false, 3, -2, 1, 2, 2, &[1u8, 2][..]));
        assert_eq!((&c.shape, c.player, c.opponent, c.randomness), (&TriggerShape::Circle { centre: Vec3::new(743.285706, 0.149414, -749.911865), radius: 8.0 }, true, -2, 0.5));
    }

    #[test]
    fn controlled_trains() {
        let r = parse("numBangers 2

a_prop_autox_easy_uptown_r01a_x -416.014282	3.100362	-664.242432  1.000000	0.000000	0.000000  5.000000  0.000000  \"\" \"\" \"\" \"\" 
t_prop_race_flare_01x 1 2 3  0 0 1  5 0 \"\" \"\" \"\" \"\"
numOfLaps 2").unwrap();
        assert_eq!(r.bangers.len(), 2);
        assert_eq!(r.laps, Some(2));
        assert_eq!(r.bangers[0].pack().as_deref(), Some("a_prop_autox_easy_uptown_r01"));
        assert_eq!(r.bangers[1].pack().as_deref(), Some("t_prop_race_flare_01x"));
        let [x, _, z, o] = r.bangers[1].rows();
        assert!(x.distance(Vec3::Z) < 1e-6 && z.distance(-Vec3::X) < 1e-6 && o == Vec3::new(1.0, 2.0, 3.0));
        let r = parse("numControlledTrains 1 

ControlledTrain 
{
	PosDir -410.602997	7.150000	319.283997  -0.944315	0.000000	0.329044 
	Properties 35.000000  
}
").unwrap();
        assert_eq!(r.controlled_trains, vec![ControlledTrain { position: Vec3::new(-410.602997, 7.15, 319.283997), direction: Vec3::new(-0.944315, 0.0, 0.329044), speed: 35.0 }]);
    }

    #[test]
    fn road_lists() {
        let r = parse("NumAmbientRoads 2 \nAmbientRoads \n{\n\t154  2.000000 \n\t21  0.500000 \n}\nNumClosedRoads 2 \nClosedRoads \n{\n\t136  \n\t135  \n}\n").unwrap();
        assert_eq!(r.ambient_roads, vec![(154, 2.0), (21, 0.5)]);
        assert_eq!(r.closed_roads, vec![136, 135]);
    }

    #[test]
    fn cop_immune() {
        let r = parse("numAutoCopNodes 1 

CopImmune 594.902344	0.000000	37.792969  128.311066  
NumPowerUps 0
").unwrap();
        assert_eq!(r.cop_immune, vec![(Vec3::new(594.902344, 0.0, 37.792969), 128.311066)]);
    }

    #[test]
    fn personality_keys_are_read_from_their_block() {
        let r = parse("numOpponents 1
Opponent
{
	CarType vp_a
	PosDir 0 0 0 0 0 1
	numPersonality 3
	Personality
	{
		RamsPlayer -2
		UseBurnoutStart -1
		UseEarlyStart -2.000000
	}
	Route
	{
		numWaypoints 0
	}
}
").unwrap();
        assert_eq!(r.opponents[0].rams_player, -2);
        assert_eq!(r.opponents[0].early_start, -2.0);
    }

    #[test]
    fn cop_keys() {
        let r = parse("numOpponents 1
Opponent
{
	CarType vp_cop
	PosDir 0 0 0 0 0 1
	RespawnCop 0
	CopBehaveRam 1
	CopBehaveBlock 1
	CopBehaveAlongside 0
	AttackPlayersOnly 1
	Route
	{
		numWaypoints 0
	}
}
").unwrap();
        assert_eq!(r.opponents[0].cop, CopKeys { respawn: false, players_only: true, tactics: [false, true, false, true] });
        assert!(r.opponents[0].enabled_at_start);
        assert!(r.opponents[0].competitor);
        assert_eq!(r.opponents[0].early_start, 0.0);
        let d = parse("numOpponents 1
Opponent
{
	CarType vp_cop
	PosDir 0 0 0 0 0 1
	DisabledAtStart 1
	NonCompetitorAI 1
	Route
	{
		numWaypoints 0
	}
}
").unwrap();
        assert!(!d.opponents[0].enabled_at_start);
        assert!(!d.opponents[0].competitor);
    }

    const SAMPLE: &str = "RaceType cp_ordered\nNumOfLaps 2 \nPlayerPosDir 1.0\t0.0\t2.0  -1.0\t0.0\t0.0 \nnumCheckpoints 1 \n\nCheckpoint 5 0 6  7.4  32.9  500.0  0.0  Arrow 4.0  0  Type Normal \nnumOpponents 1 \n\nOpponent\n{\n\tCarType vp_saleens7_04\n\tPosDir 3 0 4  0 0 1 \n\tRoute\n\t{\n\t\tnumWaypoints 0\n\t}\n}\nCutSceneList\n{\n\tnumCutSceneNodes 2\n\tCutScene 5\n\t{\n\t\tfilename 2 a_2c\n\t\tfilename 3 a_3c\n\t\tPos 10 0 0\n\t\tEndPos 5 0 0\n\t}\n\tFinishingCutScene 7\n\t{\n\t\tfilename 2 b\n\t\tPos 0 0 0\n\t\tEndPos 0 0 0\n\t}\n}\n";

    #[test]
    fn parses_the_powerups() {
        let r = parse("RaceType tag
NumPowerUps 1

PowerUp
{
	Position 1 7 -2 
	Radius 5.0  5.5 
	Height 4.0 
	PickupType Powerup
	ResetOnLap 1 
	MysteryPowerUp 0 
	DisableInAIGame 0 
	SpawnInterval 3.0 
	NumPowerUpTypes 4 
	{
		Nitro
		SwapPosition
		Bouncy
		Decoy
	}
}
PowerUp
{
	PickupType Flag
}
").unwrap();
        assert_eq!(r.powerups.len(), 1);
        let p = &r.powerups[0];
        assert_eq!((p.position, p.radius, p.radius2, p.height, p.kind), (Vec3::new(1.0, 7.0, -2.0), 5.0, 5.5, 4.0, 0));
        assert!(p.reset_on_lap && !p.mystery && !p.disable_in_ai);
        assert_eq!(p.spawn_interval, 3.0);
        assert_eq!(p.types, 1 | 1 << 1 | 1 << 11);
    }

    #[test]
    fn parses_the_finishing_grid() {
        let r = parse("RaceType cp_ordered
FinishingGrid 2
{
	RacerData -637.5	0.0	-952.0  0.0	0.0	-1.0 
	RacerData 1 2 3  1 0 0 
	RacerData 9 9 9  1 0 0 
}
").unwrap();
        assert_eq!(r.finishing_grid.len(), 2);
        let (p, h) = r.finish_spot(0).unwrap();
        assert_eq!(p, Vec3::new(-637.5, 0.0, -952.0));
        assert!(h.abs() < 1e-6, "{h}");
        assert!((r.finish_spot(1).unwrap().1 + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!(r.finish_spot(2).is_none());
    }

    #[test]
    fn parses_a_race() {
        let r = parse(SAMPLE).unwrap();
        assert_eq!(r.race_type, "cp_ordered");
        assert_eq!(r.laps, Some(2));
        let (p, h) = r.start().unwrap();
        assert_eq!(p, Vec3::new(1.0, 0.0, 2.0));
        assert!((h - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(r.checkpoints.len(), 1);
        assert_eq!(r.opponents[0].car, "vp_saleens7_04");
        assert_eq!(r.opponents[0].position, Vec3::new(3.0, 0.0, 4.0));
        let intro = r.intro.as_ref().unwrap();
        assert_eq!(intro.pick(3), Some(("a_3c", Vec3::new(10.0, 0.0, 0.0), -Vec3::X)));
        assert_eq!(intro.pick(4), None);
        assert_eq!(racer_count(&r, |_| Some(0)), 2);
        assert_eq!(racer_count(&r, |_| Some(9)), 1);
    }

    /// Every shipped `.rac` parses (data present only).
    #[test]
    fn shipped_races_parse() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/race");
        if !root.dir_on_disk() {
            return;
        }
        let mut stack = vec![root];
        let (mut n, mut with_start, mut with_camera) = (0, 0, 0);
        let mut ambients = [0usize; 5];
        let (mut shapes, mut lists, mut kinds, mut bad_index) = ([0usize; 3], [0usize; 2], std::collections::BTreeMap::new(), 0);
        while let Some(d) = stack.pop() {
            for e in crate::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.dir_on_disk() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rac") {
                    let text = String::from_utf8_lossy(&crate::overlay::read(&p).unwrap()).into_owned();
                    let r = parse(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                    n += 1;
                    with_start += r.player.is_some() as usize;
                    with_camera += r.pre_race_camera.as_ref().is_some_and(|c| c.pick(1).is_some()) as usize;
                    for t in r.triggers.iter().chain(&r.timer_triggers) {
                        shapes[match t.shape { TriggerShape::Line { .. } => 0, TriggerShape::Circle { .. } => 1, TriggerShape::Timer(_) => 2 }] += 1;
                        for e in &t.events {
                            *kinds.entry(e.kind).or_insert(0usize) += 1;
                            if e.kind == 10 && !(0..r.controlled_ambients.len() as i32).contains(&e.index) {
                                bad_index += 1;
                            }
                        }
                    }
                    lists[0] += r.triggers.len();
                    lists[1] += r.timer_triggers.len();
                    for a in &r.controlled_ambients {
                        ambients[0] += 1;
                        ambients[1] += a.wrecked as usize;
                        ambients[2] += a.parked as usize;
                        ambients[3] += a.on_fire as usize;
                        ambients[4] += a.stays_still() as usize;
                    }
                }
            }
        }
        assert_eq!(n, 925);
        // All, Wrecked, Parked, OnFire, staying still (FUN_00230268).
        assert_eq!(ambients, [16660, 60, 3315, 4, 4761]);
        // Line / Circle / Timer, the two lists, the event kinds, and kind-10 events naming no record.
        assert_eq!((shapes, lists, kinds.into_iter().collect::<Vec<_>>(), bad_index), ([16972, 54, 2302], [17026, 2302], vec![(10, 12766), (12, 184), (16, 10263), (22, 2436)], 0));
        assert!(with_camera >= 261, "{with_camera}");
        assert!(with_start > 900, "{with_start}");
    }
}

/// The world a race is set in: the `.rinf` reader's (FUN_004BE178) `City`, `Time` and `Weather` (race set-up +0x00,
/// +0x04, +0x08; race.md "`.rinf`"), lower-cased. The front end loads the city variant they name (LoadRace's
/// FUN_001A6798 compares them with the loaded world).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RaceWorld {
    pub city: Option<String>,
    pub time: Option<String>,
    pub weather: Option<String>,
}

pub fn parse_world(rinf: &str) -> RaceWorld {
    let mut w = RaceWorld::default();
    for line in rinf.lines() {
        let mut words = line.split(';').next().unwrap_or("").split_whitespace();
        let (Some(key), Some(value)) = (words.next(), words.next()) else { continue };
        let value = Some(value.to_ascii_lowercase());
        match key.to_ascii_lowercase().as_str() {
            "city" => w.city = value,
            "time" => w.time = value,
            "weather" => w.weather = value,
            _ => {}
        }
    }
    w
}

/// One race of a city's list: the `.loc` `Race { name … }` block (FUN_004B7BE8: city +0x18 names, +0x20 records) with
/// the fields its `.locinf` block (FUN_004B8148, read in the same order) puts in the record: `RaceType` +0x00,
/// `Weather` +0x0C, `Time` +0x0D, `OpponentCount` +0x0F (default 0), `NumLaps` +0x10 (default 1) and
/// `StartBeaconPosition` +0x14 (default (50, 0, 0)); and the `.loc` block's `DifficultyModifier` +0x20 (default 1),
/// `VehicleDemand` +0x24.. and `Purpose` +0x2C. locations.md.
#[derive(Clone, Debug, PartialEq)]
pub struct LocRace {
    /// As written in the `.loc`, relative to `tune/race/<city>/` with `\` separators.
    pub name: String,
    pub race_type: String,
    pub time: Option<String>,
    pub weather: Option<String>,
    pub laps: i32,
    pub opponents: i32,
    /// `AmbientDensity` → record +0x04 through FUN_004B97E0 (a / 100 for 0 <= a < 100, else 1); every shipped
    /// record has it.
    pub ambient: Option<f32>,
    /// `PedDensity` → record +0x08 through FUN_004B97E0, read only with `AmbientDensity` (FUN_004B8148 at 0x4B8280).
    pub peds: Option<f32>,
    pub start: [f32; 3],
    pub difficulty_modifier: f32,
    /// (acceleration, top speed, handling) from a preset name or a block; None when the race has no key (the record's
    /// bytes are then whatever the allocation held).
    pub vehicle_demand: Option<[f32; 3]>,
    /// (Hookman, SideQuest, Filler) weights; (1, 1, 1) from the record constructor FUN_004B9A08.
    pub purpose: [f32; 3],
    /// `CutSceneBitMask` +0x27 (default 0): bit n − 1 set when the race has an intro for n racers.
    pub cutscene_mask: u8,
    /// `NonCopetitorCarTypes n { names }` and `CopCarTypes n { names }`: the count as written (it adds to the total
    /// cars +0x0E) and the first n names (FUN_004B9B00 puts each known car in the record's four bytes +0x28, a cop
    /// with bit 7).
    pub non_competitors: (i32, Vec<String>),
    pub cops: (i32, Vec<String>),
}

/// The `VehicleDemand` presets (FUN_004B8E98): (acceleration, top speed, handling).
pub fn vehicle_demand_preset(name: &str) -> Option<[f32; 3]> {
    Some(match name.to_ascii_lowercase().as_str() {
        "handling" => [0.5, 0.7, 1.0],
        "speed_handling" => [0.5, 1.0, 1.0],
        "accel_handling" => [1.0, 0.7, 1.0],
        "accel_speed_handling" => [1.0, 1.0, 1.0],
        "accel" => [1.0, 0.7, 0.6],
        "accel_speed" => [1.0, 1.0, 0.6],
        "speed" => [0.5, 1.0, 0.6],
        _ => return None,
    })
}

/// The `Purpose` presets: (Hookman, SideQuest, Filler).
pub fn purpose_preset(name: &str) -> Option<[f32; 3]> {
    Some(match name.to_ascii_lowercase().as_str() {
        "all" => [1.0, 1.0, 1.0],
        "hookman_only" => [1.0, 0.0, 0.0],
        "hookman" => [1.0, 0.3, 0.3],
        "sidequest" => [0.3, 1.0, 0.3],
        "filler_only" => [0.0, 0.0, 1.0],
        "filler" => [0.3, 0.3, 1.0],
        "hookman_sidequest" => [1.0, 1.0, 0.3],
        "sidequest_filler" => [0.3, 1.0, 1.0],
        _ => return None,
    })
}

fn triple(n: &Node, keys: [&str; 3]) -> Option<[f32; 3]> {
    let f = |k: &str| n.child(k).and_then(|c| c.args.first()).and_then(|a| a.parse::<f32>().ok());
    Some([f(keys[0])?, f(keys[1])?, f(keys[2])?])
}

/// A city's race list: the `.loc`'s `City` name and its races in order.
pub fn parse_loc(loc: &str, locinf: &str) -> Result<(String, Vec<LocRace>)> {
    let loc = parse_tree(loc)?;
    let info = parse_tree(locinf)?;
    let city = loc.iter().find(|n| n.key.eq_ignore_ascii_case("City")).and_then(|n| n.args.first().cloned()).unwrap_or_default();
    let mut info = info.iter();
    let mut races = Vec::new();
    for r in loc.iter().filter(|n| n.key.eq_ignore_ascii_case("Race")) {
        let name = r.children.first().and_then(|n| n.args.first().cloned()).unwrap_or_default();
        let b = info.next();
        let word = |k: &str| b.and_then(|b| b.child(k)).and_then(|n| n.args.first().cloned());
        let start = b.and_then(|b| b.child("StartBeaconPosition")).map(|n| n.floats()).filter(|v| v.len() >= 3);
        // FUN_004B7BE8 reads `Name` first, then `DifficultyModifier`, `VehicleDemand` and `Purpose` each only when it
        // is the next key, in that order, and skips the rest of the block (FUN_00434440): a key after a later one is
        // ignored (two Detroit races put `Purpose` before their `VehicleDemand`).
        let mut rest = r.children.iter().skip(1).peekable();
        let mut next = |k: &str| rest.next_if(|n| n.key.eq_ignore_ascii_case(k));
        let modifier = next("DifficultyModifier");
        let demand_key = next("VehicleDemand");
        let purpose_key = next("Purpose");
        // A preset name keeps the record's values when unknown; a block reads its three keys.
        let demand = demand_key.and_then(|n| match n.args.first() {
            Some(a) => vehicle_demand_preset(a),
            None => triple(n, ["Acceleration", "TopSpeed", "Handling"]),
        });
        let purpose = purpose_key
            .and_then(|n| match n.args.first() {
                Some(a) => purpose_preset(a),
                None => triple(n, ["Hookman", "SideQuest", "Filler"]),
            })
            .unwrap_or([1.0; 3]);
        races.push(LocRace {
            name,
            race_type: word("RaceType").unwrap_or_default(),
            time: word("Time"),
            weather: word("Weather"),
            laps: word("NumLaps").and_then(|s| s.parse().ok()).unwrap_or(1),
            opponents: word("OpponentCount").and_then(|s| s.parse().ok()).unwrap_or(0),
            ambient: word("AmbientDensity").and_then(|s| s.parse::<f32>().ok()).map(|a| if (0.0..100.0).contains(&a) { a / 100.0 } else { 1.0 }),
            peds: word("AmbientDensity").and(word("PedDensity")).and_then(|s| s.parse::<f32>().ok()).map(|a| if (0.0..100.0).contains(&a) { a / 100.0 } else { 1.0 }),
            start: start.map_or([50.0, 0.0, 0.0], |v| [v[0], v[1], v[2]]),
            difficulty_modifier: modifier.and_then(|n| n.args.first()).and_then(|a| a.parse().ok()).unwrap_or(1.0),
            vehicle_demand: demand,
            purpose,
            cutscene_mask: word("CutSceneBitMask").and_then(|s| s.parse::<i32>().ok()).unwrap_or(0) as u8,
            non_competitors: car_list(b, "NonCopetitorCarTypes"),
            cops: car_list(b, "CopCarTypes"),
        });
    }
    Ok((city, races))
}

/// A `.locinf` car-type list: `<key> n { name … }` (FUN_004B8148 reads n names).
fn car_list(b: Option<&Node>, key: &str) -> (i32, Vec<String>) {
    let Some(n) = b.and_then(|b| b.child(key)) else { return (0, Vec::new()) };
    let count = n.args.first().and_then(|a| a.parse().ok()).unwrap_or(0);
    (count, n.children.iter().take(count.max(0) as usize).map(|c| c.key.clone()).collect())
}

/// A `.loc` `Hookman` block (FUN_004B89C8 → FUN_004BB420): `name` → the city's name list +0x2C (count +0x30), and a
/// 12-byte record at +0x34: `VehicleType` → +0x05 (car index), `CarConfig` → +0x08, `numRaces n` → +0x00, then
/// `forcedRace i name` → race index at +0x01 + i. The record constructor FUN_004BB3D8 sets the count 3, the car −1 and
/// the four forced races −1, and the reader expects the keys in that order, so a block whose count key is misspelt
/// (Atlanta's `Culture_2_part_1` has `numRace`) keeps the count 3 and no forced races.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocHookman {
    pub name: String,
    pub vehicle: Option<String>,
    pub config: Option<String>,
    pub num_races: u8,
    /// (slot i, race name).
    pub forced: Vec<(usize, String)>,
}

/// The career parts of a `.loc` (locations.md): the `Hookman` blocks in order and the `CareerOrder` block's
/// (order, race name) pairs (FUN_004B8DB0; each name resolved to (city, race) by FUN_004B9548 over the city records,
/// the order stored in that race record's +0x11).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocCareer {
    pub hookmen: Vec<LocHookman>,
    pub career_order: Vec<(u32, String)>,
    /// The `RaceLinkage` blocks' race names (FUN_004B8520).
    pub linkage: Vec<Vec<String>>,
}

pub fn parse_loc_career(loc: &str) -> Result<LocCareer> {
    let loc = parse_tree(loc)?;
    let mut out = LocCareer::default();
    for b in &loc {
        if b.key.eq_ignore_ascii_case("Hookman") {
            let word = |k: &str| b.child(k).and_then(|n| n.args.first().cloned());
            let mut h = LocHookman { name: word("name").unwrap_or_default(), vehicle: word("VehicleType"), config: word("CarConfig"), num_races: 3, ..Default::default() };
            if let Some(n) = b.child("numRaces") {
                h.num_races = n.args.first().and_then(|a| a.parse().ok()).unwrap_or(0);
                for f in b.children.iter().filter(|n| n.key.eq_ignore_ascii_case("forcedRace")) {
                    if let (Some(i), Some(name)) = (f.args.first().and_then(|a| a.parse().ok()), f.args.get(1)) {
                        h.forced.push((i, name.clone()));
                    }
                }
            }
            out.hookmen.push(h);
        } else if b.key.eq_ignore_ascii_case("RaceLinkage") {
            out.linkage.push(b.children.iter().map(|n| n.key.clone()).collect());
        } else if b.key.eq_ignore_ascii_case("CareerOrder") {
            for n in &b.children {
                if let (Ok(order), Some(name)) = (n.key.parse(), n.args.first()) {
                    out.career_order.push((order, name.clone()));
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod world_tests {
    #[test]
    fn rinf_names_the_race_world() {
        let w = super::parse_world("City SD
Time Dawn
Weather rainy
RaceType autocross
");
        assert_eq!((w.city.as_deref(), w.time.as_deref(), w.weather.as_deref()), (Some("sd"), Some("dawn"), Some("rainy")));
    }
}

#[cfg(test)]
mod loc_tests {
    #[test]
    fn loc_career_reads_hookmen_and_the_career_order() {
        let loc = r"City sd
Hookman
{
	name	A_1
	VehicleType	vp_x
	numRaces 3
	forcedRace	0	ordered\a
}
Hookman
{
	name B
	numRace 2
	forcedRace 0 c
}
RaceLinkage
{
	p
	f
	r
}
CareerOrder
{
	1	drag\a	;note
	13 b
}
";
        let c = super::parse_loc_career(loc).unwrap();
        assert_eq!(c.hookmen.len(), 2);
        assert_eq!((c.hookmen[0].name.as_str(), c.hookmen[0].num_races, c.hookmen[0].forced.clone()), ("A_1", 3, vec![(0, r"ordered\a".to_string())]));
        assert_eq!((c.hookmen[1].num_races, c.hookmen[1].forced.len()), (3, 0));
        assert_eq!(c.linkage, vec![vec!["p".to_string(), "f".to_string(), "r".to_string()]]);
        assert_eq!(c.career_order, vec![(1, r"drag\a".to_string()), (13, "b".to_string())]);
    }

    #[test]
    fn loc_keys_are_read_in_the_game_order() {
        let loc = "Race
{
	name	a
	DifficultyModifier 2
	VehicleDemand	accel
	Purpose	Filler_Only
}
Race
{
	name	b
	VehicleDemand
	{
		Acceleration 0.6
		TopSpeed 0.5
		Handling 0.6
	}
	DifficultyModifier 2
}
";
        let (_, r) = super::parse_loc(loc, "").unwrap();
        assert_eq!((r[0].difficulty_modifier, r[0].vehicle_demand, r[0].purpose), (2.0, Some([1.0, 0.7, 0.6]), [0.0, 0.0, 1.0]));
        assert_eq!((r[1].difficulty_modifier, r[1].vehicle_demand), (1.0, Some([0.6, 0.5, 0.6])));
    }

    #[test]
    fn loc_pairs_names_with_locinf_blocks() {
        let loc = "City sd\nRace\n{\n\tname\tordered/easy/a\n\tPurpose\tHookman_Only\n\tVehicleDemand\taccel\n}\nRace\n{\n\tname\tcircuit/easy/b\n\tDifficultyModifier 1.5\n\tPurpose\n\t{\n\t\tHookman 0.5\n\t\tSideQuest 0\n\t\tFiller 1\n\t}\n}\n";
        let info = "ordered/easy/a\n{\n\tTime\tdawn\n\tWeather\tclear\n\tRaceType\tcp_ordered\n\tNonCopetitorCarTypes 0\n\t{\n\t}\n}\nx\n{\n\tRaceType\ttag\n\tNumLaps\t3\n}\n";
        let (city, r) = super::parse_loc(loc, info).unwrap();
        assert_eq!(city, "sd");
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].name.as_str(), r[0].race_type.as_str(), r[0].laps, r[0].time.as_deref()), ("ordered/easy/a", "cp_ordered", 1, Some("dawn")));
        assert_eq!((r[1].name.as_str(), r[1].race_type.as_str(), r[1].laps, r[1].time.as_deref()), ("circuit/easy/b", "tag", 3, None));
        // `VehicleDemand` after `Purpose` is past its turn: ignored, as the game's reader does.
        assert_eq!((r[0].purpose, r[0].vehicle_demand, r[0].start, r[0].difficulty_modifier), ([1.0, 0.0, 0.0], None, [50.0, 0.0, 0.0], 1.0));
        assert_eq!((r[1].purpose, r[1].vehicle_demand, r[1].difficulty_modifier, r[1].opponents), ([0.5, 0.0, 1.0], None, 1.5, 0));
    }
}

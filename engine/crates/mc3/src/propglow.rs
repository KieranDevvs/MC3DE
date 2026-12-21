//! The prop lights' glows (glow.md "Prop light glows", R-15). The prop manager's collection FUN_0038C520 →
//! FUN_0038CB68 picks the props to draw for a view and gives each a fade byte (+0x283C); pass 0x200 then sets mcGlow
//! +0xA8 = fade / 256 and calls each lit prop's draw (FUN_0038EC00 → FUN_00396DA8), which emits every light through
//! FUN_00259FA0 → FUN_00252300: a fixed-size glow record with the definition's flare (flag 1, pass 3 `fx_glowstar`),
//! glow (flag 2, pass 1) and cone (flag 8, pass 4) colours.
//!
//! The collection walks the prop manager's cell lists (carried by the library, `mc3_assets::prop::Library`): cell 0
//! (the props larger than half a cell) first, then the light-grid cells in a spiral out from the camera's cell, each
//! cell's sphere tested against the frustum, the occluders and the draw distance of its list's first prop, up to 512
//! props per view.
//!
//! Each frame the props collected last time (manager +0x3C lists) follow their current matrix (FUN_0038CEF0 → vt+0x44
//! FUN_00387F18 → FUN_0038EF00): a knocked-over lit prop's lights move with it and it is re-filed in the cell lists
//! (FUN_0038D0A8). The game runs it in the update (App_UpdateWorld 0x1A38E4 → FUN_00392190 → FUN_0038CEF0), after the
//! physics world step and before the frame's draw collects again; the port runs it in the frame build, after the
//! steps and before `queue`.

use crate::glow::{self, Entry, Far, Record};
use glam::{Mat4, Vec3, Vec4};
use mc3_assets::prop::{Library, LitProp};

/// The light grid: city manager DAT_00615B40 +0x26C columns, +0x270 rows, +0x274 / +0x278 origin in cells (cell size
/// DAT_00615B44 = 40). The manager is the root of the variant's `resources/city/<city>_<time>_<weather>.pck` (Level_Load
/// 0x1A8FD0, type 0x43), so these are stored there, after the cell count +0x268 = columns × rows (city.md "Object
/// light rig").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub width: i32,
    pub rows: i32,
    pub origin: (i32, i32),
}

impl Grid {
    /// The grid of a city pck (root 0x80).
    pub fn read(data: &[u8]) -> Option<Grid> {
        let at = |o: usize| data.get(0x80 + o..0x84 + o).map(|b| i32::from_le_bytes(b.try_into().unwrap()));
        Some(Grid { width: at(0x26C)?, rows: at(0x270)?, origin: (at(0x274)?, at(0x278)?) })
    }

    /// FUN_00257B98 / FUN_0038D2E8: the cell index of (column, row), −1 outside.
    pub fn index(&self, col: i32, row: i32) -> i32 {
        if (0..self.width).contains(&col) && (0..self.rows).contains(&row) { row * self.width + col } else { -1 }
    }
}

const CELL: f32 = 40.0;
/// FUN_0038CB68 stops at 0x200 collected props per view.
const MAX_PROPS: usize = 0x200;

/// The `parFileIO` sizes FUN_00252300 reads from the city manager: `flare_size` (+0x88, manager +0xC8) and
/// `light_glow_size` (+0x7C, manager +0xBC).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub flare_size: f32,
    pub glow_size: f32,
}

/// DAT_00617F54 / DAT_00617F58 / DAT_00617F60 (initialised data, never written): the fade start (× the draw distance),
/// the draw-distance scale and the off-screen distance under which lit props are still collected.
const FADE_START: f32 = 0.75;
const DRAW_SCALE: f32 = 1.0;
const NEAR_LIT: f32 = 45.0;

/// FUN_0038CB68's test for one prop: `depth` = the sphere centre's view depth |z| (FUN_0039C5C0), `split` = more than
/// one local player (DAT_00617F64: the draw distance halves). Returns the fade byte +0x283C, or None when the prop is
/// not collected: d = max(0, depth − radius) must be below the draw distance D; it is 255 up to 0.75 D and
/// ~(byte)((d − 0.75 D) / (0.25 D) · 255) beyond.
pub fn fade(p: &LitProp, depth: f32, split: bool) -> Option<u8> {
    let draw = draw_distance(p, split);
    let start = draw * FADE_START;
    let d = (depth.abs() - p.radius).max(0.0);
    if draw <= d {
        return None;
    }
    Some(if start < d { !(((d - start) / (draw - start) * 255.0) as i32 as u8) } else { 255 })
}

/// FUN_0038CB68's mesh-pass fade +0x203C for a collected prop at `depth`: with F = 0.75 D (DAT_00617F54 × the
/// draw distance, halved in split screen), 255 up to F / 2, (int)((F − d) · 255 / (F − F / 2)) beyond, 0 from F.
/// The mesh passes (FUN_0038C520 with a pass other than 1 and 0x200) skip a prop whose byte is 0.
pub fn mesh_fade(p: &LitProp, depth: f32, split: bool) -> u8 {
    let f = draw_distance(p, split) * FADE_START;
    let d = (depth.abs() - p.radius).max(0.0);
    if f <= d {
        0
    } else if f * 0.5 < d {
        ((f - d) * (255.0 / (f - f * 0.5))) as i32 as u8
    } else {
        255
    }
}

/// FUN_0038C520's base colour alpha for a mesh fade byte b, / 0x80: a = 255 from b = 0x40, else 4b, then (a + 1) >> 1.
/// Passes 8 and 0x20 invert a, which is exactly 0x80 − this.
pub fn mesh_strength(b: u8) -> f32 {
    let a = if b < 0x40 { (b as u32) << 2 } else { 255 };
    ((a + 1) >> 1) as f32 / 128.0
}

fn draw_distance(p: &LitProp, split: bool) -> f32 {
    if split { p.draw_distance * 0.5 } else { p.draw_distance }
}

/// FUN_00259FA0 for one light at mcGlow +0xA8 = `alpha`: None when its flags +0x22 lack bit 2 or it flashes (+0x80
/// bit 0) and cos(clock · (direction.z + 12) + (x + z) · π · 2.4333334) is negative; else FUN_00252300's record. The
/// flashing factor scales the glow and flare colours (all four components); the alphas are × `alpha`.
pub fn record(l: &mc3_assets::prop::PlacedLight, par: &Params, alpha: f32, clock: f32, eye: Vec3) -> Option<Record> {
    if l.flags & 4 == 0 {
        return None;
    }
    let def = &l.def;
    let f = if def.flags & 1 != 0 {
        let f = (clock * (l.direction.z + 12.0) + (l.position.x + l.position.z) * std::f32::consts::PI * 2.433_333_4).cos();
        if f < 0.0 {
            return None;
        }
        f
    } else {
        1.0
    };
    let (flare, glow) = (def.flare_color * f, def.glow_color * f);
    let col = |c: Vec4| c.truncate().extend(c.w * alpha);
    let flags = (def.draw_flare as u8) | ((def.draw_glow as u8) << 1) | ((def.draw_cone as u8) << 3);
    Some(Record {
        colors: [col(flare), col(glow), col(def.cone_color), Vec4::ONE],
        position: l.position,
        star_size: par.flare_size * def.flare_size,
        soft_size: par.glow_size * def.flare_size,
        star_raise: def.flare_offset,
        soft_raise: def.glow_offset,
        cone_size: def.cone_size,
        cone_raise: def.cone_offset,
        intensity: 1.0,
        distance: l.position.distance(eye),
        fixed: true,
        flags,
        second: 0.02,
        z_row: l.direction,
        directional: def.flags & 2 != 0,
    })
}

/// The view's inputs: the eye, the view matrix (for the depth), the frustum and occluder tests, the split-screen
/// flag, the game clock (DAT_0070E524), the facing cut (`sm_fov`), the glow range (DAT_00615B14) and tan(fov / 2).
pub struct View<'a> {
    pub eye: Vec3,
    pub view: Mat4,
    pub in_frustum: &'a dyn Fn(Vec3, f32) -> bool,
    pub occluded: &'a dyn Fn(Vec3, f32) -> bool,
    pub split: bool,
    pub clock: f32,
    pub cut: f32,
    pub range: f32,
    pub tan_half: f32,
}

/// The library's props, cell lists and walk radius, and the city's light grid; each prop's placement as loaded and
/// the props collected by the last view.
pub struct PropGlows {
    pub lib: Library,
    pub grid: Grid,
    rest: Vec<Option<[Vec3; 4]>>,
    last: Vec<usize>,
    /// The animation objects' running state, by prop index (`propanim`).
    anims: Vec<(usize, crate::propanim::State)>,
    /// The animation voices' requests since the last `take_voices`, by prop index.
    voices: Vec<(usize, crate::propanim::Voice)>,
    /// Each traffic signal's props (signal +0x20, FUN_00392620 at the graph load; `bind_signals`).
    pub signals: Vec<Vec<usize>>,
}

/// FUN_00259A10: a light instance from its definition's local position (+0x18) and direction (+0x24) through the
/// prop's rows.
fn place_light(l: &mut mc3_assets::prop::PlacedLight, [x, y, z, o]: [Vec3; 4]) {
    let (p, d) = (l.def.position, l.def.direction);
    l.position = x * p.x + y * p.y + z * p.z + o;
    l.direction = x * d.x + y * d.y + z * d.z;
}

impl PropGlows {
    pub fn new(mut lib: Library, grid: Grid) -> PropGlows {
        // The manager's head array has one list per grid cell (+0x268); the library stores them up to its last used one.
        let cells = (grid.width.max(0) * grid.rows.max(0)) as usize;
        if lib.cells.len() < cells {
            lib.cells.resize(cells, Vec::new());
        }
        let rest = lib.props.iter().map(|p| match p.placement {
            mc3_assets::prop::Placement::Fixed(m) => Some(m),
            mc3_assets::prop::Placement::FirstLight => None,
        });
        let mut voices = Vec::new();
        let anims = lib
            .props
            .iter()
            .enumerate()
            .filter_map(|(k, p)| {
                let mut v = Vec::new();
                let s = crate::propanim::State::new(p.anim.as_ref()?, &mut v);
                voices.extend(v.into_iter().map(|v| (k, v)));
                Some((k, s))
            })
            .collect();
        PropGlows { rest: rest.collect(), last: Vec::new(), lib, grid, anims, voices, signals: Vec::new() }
    }

    /// The animation voices' requests since the last call, by prop index.
    pub fn take_voices(&mut self) -> Vec<(usize, crate::propanim::Voice)> {
        std::mem::take(&mut self.voices)
    }

    /// FUN_00392620 for each light prop a signal names (FUN_00508058: name, position): among the library's
    /// instances of that type in its type's class list (+0x4D), the one whose matrix origin is nearest in x / z with a
    /// squared distance below 1e7 (the first of equals); none without one.
    pub fn bind_signals(&mut self, signals: &[mc3_assets::roadgraph::Signal]) {
        self.signals = signals
            .iter()
            .map(|s| {
                s.lights
                    .iter()
                    .filter_map(|(name, at)| {
                        let mut best = (None, 1e7f32);
                        for (k, p) in self.lib.props.iter().enumerate() {
                            if p.class != u32::from(p.kind) || !p.extras.name.eq_ignore_ascii_case(name) {
                                continue;
                            }
                            let o = self.rest[k].map_or(p.rows()[3], |r| r[3]);
                            let d = (at.x - o.x).powi(2) + (at.z - o.z).powi(2);
                            if d < best.1 {
                                best = (Some(k), d);
                            }
                        }
                        best.0
                    })
                    .collect()
            })
            .collect();
    }

    /// Signal `signal`'s props, as the physics keys them (class, index in the class list).
    pub fn signal_props(&self, signal: usize) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.signals.get(signal).into_iter().flatten().map(|&k| (self.lib.props[k].class, self.lib.props[k].index))
    }

    /// FUN_0038D730(prop k, state, reset): its animation object's state (`propanim::State::set` / `reset_to`) and its
    /// lights (`propanim::set_lights`).
    pub fn set_state(&mut self, k: usize, state: usize, reset: bool) {
        let Some(p) = self.lib.props.get_mut(k) else { return };
        if let (Some(anim), Some((_, s))) = (&p.anim, self.anims.iter_mut().find(|(j, _)| *j == k)) {
            let mut v = Vec::new();
            if reset {
                s.reset_to(anim, state, &mut v);
            } else {
                s.set(anim, state, &mut v);
            }
            self.voices.extend(v.into_iter().map(|v| (k, v)));
        }
        let mut flags: Vec<u8> = p.lights.iter().map(|l| l.flags).collect();
        crate::propanim::set_lights(&p.extras.light_states, &mut flags, state as i32, reset);
        for (l, f) in p.lights.iter_mut().zip(flags) {
            l.flags = f;
        }
    }

    /// FUN_00507EC0's prop part for signal `signal` given the light bits `bits`: FUN_0038D730(prop, state, 1) on each
    /// of its props (`propanim::signal_prop_state`).
    pub fn set_signal(&mut self, signal: usize, bits: u8) {
        let Some(state) = crate::propanim::signal_prop_state(bits) else { return };
        let props = self.signals.get(signal).cloned().unwrap_or_default();
        for k in props {
            self.set_state(k, state, true);
        }
    }

    /// FUN_00507A48 for a controller's signals (in order): the first signal with props whose type name holds
    /// `drawbridge` (FUN_005082A8) gives up to two of them, as each one's sphere (centre vt+0x10, radius vt+0x14) for
    /// the hold FUN_00507AF8.
    pub fn bridges(&self, signals: &[u16]) -> Vec<(Vec3, f32)> {
        for &s in signals {
            let found: Vec<(Vec3, f32)> = self
                .signals
                .get(s as usize)
                .into_iter()
                .flatten()
                .filter(|&&k| self.lib.props[k].extras.name.contains("drawbridge"))
                .take(2)
                .map(|&k| (self.lib.props[k].world_centre(), self.lib.props[k].radius))
                .collect();
            if !found.is_empty() {
                return found;
            }
        }
        Vec::new()
    }

    /// FUN_00392190's loop over the class lists 15..28 (0x392378..0x3924BC), in list order: a prop whose type has a
    /// state-0 track (+0x64) runs vt+0x44 only while its sphere centre (vt+0x10, FUN_0038EDE0) is within min(type
    /// +0x9C + radius, 300) m of `car` (the first player's vehicle, FUN_0051B808 +0x24), the sum quartered with two
    /// local players; the others always. vt+0x44 steps the animation (FUN_0038FA30) and moves the prop (vt+0x54:
    /// re-filed and its lights placed, FUN_0038EF00). Returns the props whose vt+0x44 ran, for the rest of FUN_0038D9C0,
    /// and the animated props' moves (`pose · placement⁻¹`) by (class, index) for their city instances.
    pub fn animate(&mut self, dt: f32, car: Vec3, players: usize, split: bool) -> (Vec<usize>, std::collections::HashMap<(u32, u32), Mat4>) {
        let mut ran = Vec::new();
        let mut moves = std::collections::HashMap::new();
        let mut a = 0;
        for k in 0..self.lib.props.len() {
            let p = &self.lib.props[k];
            if !(15..=28).contains(&p.class) {
                continue;
            }
            while a < self.anims.len() && self.anims[a].0 < k {
                a += 1;
            }
            if p.anim.as_ref().is_some_and(|a| a.tracks[0].is_some()) {
                let reach = (p.draw_distance + p.radius) * if players < 2 { 1.0 } else { 0.25 };
                let reach = reach.min(300.0);
                if reach * reach <= p.world_centre().distance_squared(car) {
                    continue;
                }
            }
            ran.push(k);
            let (Some(anim), Some((_, state))) = (&p.anim, self.anims.get_mut(a).filter(|(j, _)| *j == k)) else { continue };
            let mut v = Vec::new();
            let rows = crate::propanim::step(anim, state, dt, &mut v);
            self.voices.extend(v.into_iter().map(|v| (k, v)));
            // Without a track the prop keeps the matrix it was last given.
            let Some(rows) = rows else {
                if let Some(rest) = self.rest[k] {
                    let mat = |[x, y, z, o]: [Vec3; 4]| Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), o.extend(1.0));
                    moves.insert((p.class, p.index), mat(p.rows()) * mat(rest).inverse());
                }
                continue;
            };
            let mat = |[x, y, z, o]: [Vec3; 4]| Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), o.extend(1.0));
            if let Some(rest) = self.rest[k] {
                moves.insert((p.class, p.index), mat(rows) * mat(rest).inverse());
            }
            self.lib.props[k].placement = mc3_assets::prop::Placement::Fixed(rows);
            self.refile(k, split);
            for l in &mut self.lib.props[k].lights {
                place_light(l, rows);
            }
        }
        (ran, moves)
    }

    /// FUN_00257B98 for a position: the light-grid cell index, −1 outside.
    fn cell_of(&self, at: Vec3) -> i32 {
        self.grid.index((at.x / CELL).floor() as i32 - self.grid.origin.0, (at.z / CELL).floor() as i32 - self.grid.origin.1)
    }

    /// FUN_0038D0A8: file prop k by its matrix. A prop whose radius exceeds half a cell goes at the head of cell 0;
    /// any other into its origin's cell before the first prop whose draw distance (halved in split screen) is not
    /// above its own, or at the end; outside the grid it leaves the lists. Unchanged cells keep their place.
    fn refile(&mut self, k: usize, split: bool) {
        let p = &self.lib.props[k];
        let cell = if CELL * 0.5 < p.radius { 0 } else { self.cell_of(p.rows()[3]) };
        if i32::from(p.cell) == cell {
            return;
        }
        if 0 <= p.cell
            && let Some(list) = self.lib.cells.get_mut(p.cell as usize)
        {
            list.retain(|&j| j != k);
        }
        self.lib.props[k].cell = cell as i16;
        if cell < 0 {
            return;
        }
        let own = draw_distance(&self.lib.props[k], split);
        let props = &self.lib.props;
        let list = &mut self.lib.cells[cell as usize];
        let at = if cell == 0 { 0 } else { list.iter().position(|&j| draw_distance(&props[j], split) <= own).unwrap_or(list.len()) };
        list.insert(at, k);
    }

    /// A prop made at run time (the race props): appended and filed (FUN_0038D608 → FUN_0038D0A8).
    pub fn add(&mut self, p: LitProp, split: bool) {
        self.rest.push(match p.placement {
            mc3_assets::prop::Placement::Fixed(m) => Some(m),
            mc3_assets::prop::Placement::FirstLight => None,
        });
        self.lib.props.push(p);
        self.refile(self.lib.props.len() - 1, split);
    }

    /// FUN_0038CE88: whether prop `k` was in the last collection (the manager's +0x3C lists).
    pub fn was_collected(&self, k: usize) -> bool {
        self.last.contains(&k)
    }

    /// FUN_0038D330 (at the play start, the race outro and the finishing camera): the four views' collection lists
    /// (manager +0x3C, 4 × 512 pointers) and their counts (+0x2C) zeroed, so until the next collection no prop counts
    /// as collected (FUN_0038CE88) and FUN_0038CEF0 walks none.
    pub fn clear_collected(&mut self) {
        self.last.clear();
    }

    /// The props `pick` names back at their placements, filed there with their lights (FUN_00388318: FUN_00388480, then
    /// vt+0x54 → FUN_0038EF00). The classes 15..29 keep their animated matrix.
    pub fn to_rest(&mut self, split: bool, pick: impl Fn((u32, u32)) -> bool) {
        for k in 0..self.lib.props.len() {
            let p = &self.lib.props[k];
            let Some(rest) = self.rest[k] else { continue };
            if (15..30).contains(&p.kind) || !pick((p.class, p.index)) || p.rows() == rest {
                continue;
            }
            self.lib.props[k].placement = mc3_assets::prop::Placement::Fixed(rest);
            self.refile(k, split);
            for l in &mut self.lib.props[k].lights {
                place_light(l, rest);
            }
        }
    }

    /// FUN_0038CEF0: each prop collected last time, unless its type's +0x4D is 15..29, follows its current matrix
    /// (FUN_00387F18 → FUN_0038EF00: re-filed, then each light placed by FUN_00259A10). `moved` holds the physics
    /// props' transforms relative to their placements, by (class, index); props not in it keep their placement.
    /// Returns the props whose vt+0x44 ran (for their effects, `propfx`), in order.
    pub fn follow(&mut self, moved: &std::collections::HashMap<(u32, u32), Mat4>, split: bool) -> Vec<usize> {
        let mut ran = Vec::new();
        for k in std::mem::take(&mut self.last) {
            let p = &self.lib.props[k];
            if (15..30).contains(&p.kind) {
                continue;
            }
            ran.push(k);
            let (Some(rest), Some(m)) = (self.rest[k], moved.get(&(p.class, p.index))) else { continue };
            let w = *m * Mat4::from_cols(rest[0].extend(0.0), rest[1].extend(0.0), rest[2].extend(0.0), rest[3].extend(1.0));
            let rows = [w.x_axis.truncate(), w.y_axis.truncate(), w.z_axis.truncate(), w.w_axis.truncate()];
            self.lib.props[k].placement = mc3_assets::prop::Placement::Fixed(rows);
            self.refile(k, split);
            for l in &mut self.lib.props[k].lights {
                place_light(l, rows);
            }
        }
        ran
    }

    /// FUN_0038CB68 for one cell list: props in list order while fewer than 512 are collected; each must be enabled,
    /// not beyond its draw distance D from the cell (D ≤ `cell_depth` − radius skips it), have d = max(0, |view
    /// depth| − radius) < D, be on screen or a lit prop nearer than 45 m, and not be occluded.
    fn collect(&self, v: &View, cell_depth: f32, list: &[usize], out: &mut Vec<(usize, u8)>) {
        for &k in list {
            if MAX_PROPS <= out.len() {
                return;
            }
            let p = &self.lib.props[k];
            if !p.enabled {
                continue;
            }
            let draw = draw_distance(p, v.split) * DRAW_SCALE;
            if draw <= cell_depth - p.radius {
                continue;
            }
            let centre = p.world_centre();
            let depth = v.view.transform_point3(centre).z;
            let Some(fade) = fade(p, depth, v.split) else { continue };
            let d = (depth.abs() - p.radius).max(0.0);
            if !(v.in_frustum)(centre, p.radius) && !(d < NEAR_LIT && !p.lights.is_empty()) {
                continue;
            }
            if (v.occluded)(centre, p.radius) {
                continue;
            }
            out.push((k, fade));
        }
    }

    /// FUN_0038C520(manager, 1): the props collected for this view with their fade bytes, in collection order.
    pub fn collected(&self, v: &View) -> Vec<(usize, u8)> {
        let mut out = Vec::new();
        let Some(cell0) = self.lib.cells.first() else { return out };
        self.collect(v, 0.0, cell0, &mut out);
        let radius = if v.split { self.lib.walk_radius * 0.5 } else { self.lib.walk_radius };
        let n = ((radius + CELL * 0.5) / CELL + 0.5) as i32;
        let (ox, oz) = self.grid.origin;
        let cam = ((v.eye.x / CELL).floor() as i32 - ox, (v.eye.z / CELL).floor() as i32 - oz);
        let far = CELL * 1.4142;
        // The spiral (iVar14 / iVar13 the column / row offsets, iStack_8c / iStack_88 the arm lengths, iStack_84 the
        // axis, bVar2 the direction).
        let (mut x, mut z, mut arm_x, mut arm_z, mut along_x, mut forward) = (0i32, 0i32, 1i32, 1i32, false, true);
        for _ in 0..(4 * n * n + 1).max(0) {
            let (col, row) = (cam.0 + x, cam.1 + z);
            // FUN_0038D2E8: −1 outside the grid; cell 0 is not walked.
            let idx = self.grid.index(col, row);
            if let Some(list) = (0 < idx).then(|| self.lib.cells.get(idx as usize)).flatten().filter(|l| !l.is_empty()) {
                let centre = Vec3::new(((col + ox) as f32) * CELL + CELL * 0.5, 0.0, ((row + oz) as f32) * CELL + CELL * 0.5);
                let near = (x.abs() <= 1) && (z.abs() <= 1);
                let r = if near { far } else { far * 0.5 };
                if (v.in_frustum)(centre, r) {
                    let depth = (v.view.transform_point3(centre).z.abs() - CELL).max(0.0);
                    let head = draw_distance(&self.lib.props[list[0]], v.split);
                    if depth <= head && !(v.occluded)(centre, r) {
                        self.collect(v, depth, list, &mut out);
                    }
                }
            }
            if !along_x {
                if forward {
                    z += 1;
                    if z == arm_z {
                        along_x = true;
                    }
                } else {
                    z -= 1;
                    if z == -arm_z {
                        arm_z += 1;
                        along_x = true;
                    }
                }
            } else if forward {
                x += 1;
                if x == arm_x {
                    along_x = false;
                    forward = false;
                }
            } else {
                x -= 1;
                if x == -arm_x {
                    arm_x += 1;
                    along_x = false;
                    forward = true;
                }
            }
        }
        out
    }

    /// The props the mesh passes draw for this view (R-06), by index into the library's props: those collected
    /// (FUN_0038C520(manager, 1)) whose mesh fade (`mesh_fade`) is above 0; its byte, 0 = not drawn, and
    /// its place in the draw (the passes walk the collected props last to first).
    pub fn meshes(&self, v: &View) -> Vec<(u8, u32)> {
        let mut on = vec![(0, 0); self.lib.props.len()];
        for (at, (k, _)) in self.collected(v).into_iter().rev().enumerate() {
            let p = &self.lib.props[k];
            on[k] = (mesh_fade(p, v.view.transform_point3(p.world_centre()).z, v.split), at as u32);
        }
        on
    }

    /// Pass 4 (FUN_0038C520(manager, 4), a mesh pass: the collected props last to first, those whose mesh fade is 0
    /// skipped): FUN_00396DA8 copies the prop's matrix (class vt+0x24) to 0x6C3210 and, for a type with lights, calls
    /// FUN_0025A1A8(origin y 0x6C3238, light) for each: with the light's flags +0x22 bit 2, and for a flashing
    /// definition (+0x80 bit 0) only while `record`'s cosine is not negative (it does not scale the colour here),
    /// FUN_00255EE0(2, 10, origin y, 0, …) with axes x / y identity, z row the light's direction, the light's
    /// position, `reflection_color` +0x70 and directional = definition +0x80 bit 1 (`glow::road_reflection`).
    /// Appended to `list` under FUN_00251AA8's caps (`entries_full`: the view's glow entries at pass 4).
    pub fn reflections(&self, v: &View, road: &glow::RoadView, entries_full: bool, list: &mut Vec<crate::particles::Sprite>) {
        for (k, _) in self.collected(v).into_iter().rev() {
            let p = &self.lib.props[k];
            if mesh_fade(p, v.view.transform_point3(p.world_centre()).z, v.split) == 0 {
                continue;
            }
            let ground = p.rows()[3].y;
            for l in &p.lights {
                if l.flags & 4 == 0 {
                    continue;
                }
                let def = &l.def;
                if def.flags & 1 != 0 && (v.clock * (l.direction.z + 12.0) + (l.position.x + l.position.z) * std::f32::consts::PI * 2.433_333_4).cos() < 0.0 {
                    continue;
                }
                let s = glow::road_reflection(road, 2.0, 10.0, ground, 0.0, l.position, l.direction, def.reflection_color, def.flags & 2 != 0);
                glow::push_reflection(list, entries_full, s);
            }
        }
    }

    /// Pass 0x200: the collected props last to first, each lit one's lights queued (face FUN_002541B0, queue
    /// FUN_00251AA8 0xC0) at mcGlow +0xA8 = fade / 256. Each light's flag bit 3 records whether its entry was queued
    /// (the class-0 placement reads it next frame).
    /// `env`: mcGlow's environment-map list (flag 0x40 of the 0xC0), when the map draws it.
    pub fn queue(&mut self, v: &View, par: &Params, players: usize, entries: &mut Vec<Entry>, far: &mut Vec<Far>, mut env: Option<&mut glow::EnvGlows>) {
        let collected = self.collected(v);
        self.last = collected.iter().map(|&(k, _)| k).collect();
        for &(k, fade) in collected.iter().rev() {
            let alpha = fade as f32 * 0.003_906_25;
            for l in &mut self.lib.props[k].lights {
                let Some(mut rec) = record(l, par, alpha, v.clock, v.eye) else { continue };
                glow::face(&mut rec, v.eye, v.cut);
                if glow::push_env(&rec, v.range, v.tan_half, players, entries, far, env.as_deref_mut()) {
                    l.flags |= 8;
                } else {
                    l.flags &= !8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc3_assets::prop::{LightDef, Placement, PlacedLight};

    fn prop(draw: f32, radius: f32) -> LitProp {
        LitProp { placement: Placement::Fixed([Vec3::X, Vec3::Y, Vec3::Z, Vec3::ZERO]), class: 9, index: 0, kind: 0, cell: -1, centre: Vec3::ZERO, radius, draw_distance: draw, enabled: true, lights: Vec::new(), effects: None, origin: Vec3::ZERO, extras: Default::default(), anim: None }
    }

    #[test]
    fn the_grid_is_read_from_the_city_root_and_bounds_rows() {
        let mut data = vec![0u8; 0x80 + 0x27C];
        for (o, v) in [(0x268, 64 * 62), (0x26C, 64), (0x270, 62), (0x274, -33), (0x278, -34)] {
            data[0x80 + o..0x84 + o].copy_from_slice(&(v as i32).to_le_bytes());
        }
        let g = Grid::read(&data).unwrap();
        assert_eq!(g, Grid { width: 64, rows: 62, origin: (-33, -34) });
        assert_eq!(g.index(63, 61), 61 * 64 + 63);
        assert_eq!(g.index(0, 62), -1);
        assert_eq!(g.index(64, 0), -1);
        assert!(Grid::read(&data[..0x80 + 0x270]).is_none());
    }

    #[test]
    fn props_fade_over_the_last_quarter() {
        let p = prop(100.0, 2.0);
        assert_eq!(fade(&p, -50.0, false), Some(255));
        assert_eq!(fade(&p, -77.0, false), Some(255));
        // d = 85.5: (85.5 − 75) / 25 · 255 = 107.1 → 107, ~107 = 148.
        assert_eq!(fade(&p, -87.5, false), Some(148));
        assert_eq!(fade(&p, -102.0, false), None);
        // Split screen halves the draw distance.
        assert_eq!(fade(&p, -60.0, true), None);
    }

    #[test]
    fn prop_meshes_fade_out_by_three_quarters_of_the_draw_distance() {
        // D = 100, F = 75: full to d = 37.5, then (75 − d) · 255 / 37.5, 0 from d = 75 (radius 2: depth − 2).
        let p = prop(100.0, 2.0);
        assert_eq!(mesh_fade(&p, -30.0, false), 255);
        // The base alpha (FUN_0038C520): full from byte 0x40, (4b + 1) >> 1 below; the inverted one sums to 0x80 with it.
        assert_eq!([255, 0x40, 0x3F, 1].map(|b| mesh_strength(b) * 128.0), [128.0, 128.0, 126.0, 2.0]);
        for b in 1..=255u32 {
            let inverted = if b < 0x40 { 255 - 4 * b } else { 0 };
            assert_eq!(((inverted + 1) >> 1) as f32 / 128.0, 1.0 - mesh_strength(b as u8));
        }
        assert_eq!(mesh_fade(&p, -39.5, false), 255);
        // d = 58: 17 · 6.8 = 115.6 → 115.
        assert_eq!(mesh_fade(&p, -60.0, false), 115);
        assert_eq!(mesh_fade(&p, -76.9, false), 0);
        assert_eq!(mesh_fade(&p, -77.0, false), 0);
        // Split screen: F = 37.5.
        assert_eq!(mesh_fade(&p, -40.0, true), 0);
    }

    fn view<'a>(eye: Vec3, inf: &'a dyn Fn(Vec3, f32) -> bool, occ: &'a dyn Fn(Vec3, f32) -> bool) -> View<'a> {
        View { eye, view: crate::camera::look_to_rh(eye, Vec3::NEG_Z, Vec3::Y), in_frustum: inf, occluded: occ, split: false, clock: 0.0, cut: 0.4, range: 300.0, tan_half: 1.0 }
    }

    #[test]
    fn the_walk_visits_cell_zero_then_nearby_cells_and_caps_at_512() {
        let grid = Grid { width: 4, rows: 4, origin: (0, 0) };
        let at = |x: f32, z: f32| LitProp { placement: Placement::Fixed([Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(x, 0.0, z)]), ..prop(100.0, 1.0) };
        // Cell 0: one big prop; cell 5 (col 1, row 1): one prop; cell 15 (col 3, row 3) is 2 cells away.
        let mut props = vec![at(500.0, 500.0), at(60.0, 60.0), at(140.0, 140.0)];
        let mut cells = vec![Vec::new(); 16];
        cells[0] = vec![0];
        cells[5] = vec![1];
        cells[15] = vec![2];
        let lib = Library { props: props.clone(), cells: cells.clone(), walk_radius: 100.0 };
        let pg = PropGlows::new(lib, grid);
        let (yes, no) = (|_: Vec3, _: f32| true, |_: Vec3, _: f32| false);
        let v = view(Vec3::new(60.0, 1.0, 60.0), &yes, &no);
        let got: Vec<usize> = pg.collected(&v).iter().map(|c| c.0).collect();
        // Cell 0's prop is 440 m deep, beyond its draw distance; cell 5's (the camera's cell) comes first in the
        // spiral, then cell 15 (offset (2, 2), inside n = 3), whose prop is 80 m deep (behind the camera: the depth
        // is |z|).
        assert_eq!(got, vec![1, 2]);
        // 600 props in cell 5: the cap keeps 512.
        props.extend(std::iter::repeat_n(at(60.0, 60.0), 600));
        cells[5] = (3..603).collect();
        let pg = PropGlows::new(Library { props, cells, walk_radius: 100.0 }, grid);
        assert_eq!(pg.collected(&v).len(), 512);
    }

    #[test]
    fn a_moved_prop_is_refiled_and_its_lights_follow() {
        let grid = Grid { width: 4, rows: 4, origin: (0, 0) };
        let at = |x: f32, draw: f32, cell: i16, index: u32| LitProp { placement: Placement::Fixed([Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(x, 0.0, 60.0)]), cell, index, ..prop(draw, 1.0) };
        // Prop 0 in cell 4 (col 0, row 1); cell 5 holds props 1 (draw 300) and 2 (draw 100).
        let mut props = vec![at(20.0, 200.0, 4, 0), at(60.0, 300.0, 5, 1), at(60.0, 100.0, 5, 2)];
        let light = mc3_assets::prop::PlacedLight { position: Vec3::new(20.0, 3.0, 60.0), direction: Vec3::Z, cell: 4, flags: 1, def: LightDef { position: Vec3::new(0.0, 3.0, 0.0), direction: Vec3::Z, ..flashing_def() } };
        props[0].lights.push(light);
        let mut cells = vec![Vec::new(); 16];
        cells[4] = vec![0];
        cells[5] = vec![1, 2];
        let mut pg = PropGlows::new(Library { props, cells, walk_radius: 100.0 }, grid);
        // Knocked 40 m along x and turned a quarter about y; only props collected last time follow.
        let m = Mat4::from_translation(Vec3::new(20.0, 0.0, 60.0)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2) * Mat4::from_translation(Vec3::new(-20.0, 0.0, -60.0));
        let m = Mat4::from_translation(Vec3::new(40.0, 0.0, 0.0)) * m;
        let moved = std::collections::HashMap::from([((9, 0), m)]);
        pg.follow(&moved, false);
        assert_eq!(pg.lib.cells[4], vec![0]);
        pg.last = vec![0];
        pg.follow(&moved, false);
        // Now at (60, 0, 60): cell 5, before the first prop whose draw distance is not above 200.
        assert_eq!(pg.lib.cells[4], Vec::<usize>::new());
        assert_eq!(pg.lib.cells[5], vec![1, 0, 2]);
        assert_eq!(pg.lib.props[0].cell, 5);
        let l = pg.lib.props[0].lights[0];
        assert!(l.position.distance(Vec3::new(60.0, 3.0, 60.0)) < 1e-4);
        assert!(l.direction.distance(Vec3::X) < 1e-5);
        // The reset (FUN_00388318) files it at its placement again, its light with it; another prop's does nothing.
        pg.to_rest(false, |k| k == (9, 1));
        assert_eq!(pg.lib.props[0].cell, 5);
        pg.to_rest(false, |k| k == (9, 0));
        assert_eq!((pg.lib.cells[4].clone(), pg.lib.cells[5].clone()), (vec![0], vec![1, 2]));
        assert!(pg.lib.props[0].lights[0].position.distance(Vec3::new(20.0, 3.0, 60.0)) < 1e-5);
        // A prop made at run time follows its body too.
        let mut q = prop(200.0, 1.0);
        (q.class, q.index, q.placement) = (u32::MAX, 3, Placement::Fixed([Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(20.0, 0.0, 60.0)]));
        pg.add(q, false);
        pg.last = vec![3];
        pg.follow(&std::collections::HashMap::from([((u32::MAX, 3), Mat4::from_translation(Vec3::new(40.0, 0.0, 0.0)))]), false);
        assert!(pg.lib.cells[5].contains(&3));
    }

    fn flashing_def() -> LightDef {
        LightDef {
            kind: 1,
            intensity: 50.0,
            range: 20.0,
            position: Vec3::ZERO,
            direction: Vec3::ZERO,
            color: Vec4::ONE,
            glow_color: Vec4::new(1.0, 0.5, 0.5, 0.8),
            cone_color: Vec4::ONE,
            flare_color: Vec4::ONE,
            reflection_color: Vec4::ONE,
            draw_glow: true,
            draw_cone: true,
            draw_flare: true,
            decay_rate: 100.0,
            spot_angle: 180.0,
            spot_dropoff: 1.0,
            glow_offset: 0.5,
            cone_size: 2.0,
            cone_intensity: 1.0,
            cone_offset: 0.25,
            flare_offset: 0.0,
            flare_size: 2.0,
            flags: 1,
        }
    }

    #[test]
    fn pass_four_reflects_each_drawn_light_below_the_prop_origin() {
        let grid = Grid { width: 4, rows: 4, origin: (0, 0) };
        let origin = Vec3::new(60.0, 0.5, 40.0);
        let def = LightDef { flags: 0, reflection_color: Vec4::new(1.0, 0.4, 0.36, 1.0), ..flashing_def() };
        let lit = |flags: u8| PlacedLight { position: origin + Vec3::new(0.0, 6.0, 0.0), direction: Vec3::Z, cell: 5, flags, def };
        let mut p = LitProp { placement: Placement::Fixed([Vec3::X, Vec3::Y, Vec3::Z, origin]), cell: 5, ..prop(100.0, 1.0) };
        p.lights = vec![lit(5), lit(1)];
        let mut cells = vec![Vec::new(); 16];
        cells[5] = vec![0];
        let pg = PropGlows::new(Library { props: vec![p], cells, walk_radius: 100.0 }, grid);
        let (yes, no) = (|_: Vec3, _: f32| true, |_: Vec3, _: f32| false);
        let v = view(Vec3::new(60.0, 2.0, 60.0), &yes, &no);
        let road = glow::RoadView { eye: v.eye, eye_z_y: 0.0, cut: 0.4, road: (0.25, 3.6, 0.48) };
        let mut list = Vec::new();
        pg.reflections(&v, &road, false, &mut list);
        // Only the light with flags bit 2; a 2 / 10 streak hanging s = 10 · 0.48 below the origin's y, alpha × 0.25.
        assert_eq!(list.len(), 1);
        assert!((list[0].position.y - (0.5 - 4.8)).abs() < 1e-5);
        assert!(list[0].radius.distance(glam::Vec2::new(4.8, 7.2)) < 1e-5);
        assert_eq!(list[0].color, Vec4::new(1.0, 0.4, 0.36, 0.25));
        // Full glow entries add nothing; a prop beyond its mesh fade adds nothing.
        let mut list = Vec::new();
        pg.reflections(&v, &road, true, &mut list);
        assert!(list.is_empty());
        let far = view(Vec3::new(60.0, 2.0, 120.0), &yes, &no);
        pg.reflections(&far, &road, false, &mut list);
        assert!(list.is_empty(), "d = 79 ≥ 0.75 D");
    }

    #[test]
    fn flashing_lights_skip_their_dark_half() {
        let def = flashing_def();
        let l = PlacedLight { position: Vec3::ZERO, direction: Vec3::ZERO, cell: 0, flags: 5, def };
        let par = Params { flare_size: 0.5, glow_size: 3.0 };
        // cos(12 · t) at t = 0 is 1; at t = π / 12 it is −1.
        let r = record(&l, &par, 0.5, 0.0, Vec3::new(0.0, 0.0, 10.0)).unwrap();
        assert_eq!((r.flags, r.star_size, r.soft_size, r.colors[1].w), (11, 1.0, 6.0, 0.4));
        assert!(record(&l, &par, 0.5, std::f32::consts::PI / 12.0, Vec3::ZERO).is_none());
        assert!(record(&PlacedLight { flags: 1, ..l }, &par, 0.5, 0.0, Vec3::ZERO).is_none());
    }
}

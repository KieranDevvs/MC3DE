//! The city draw's visibility (city.md "Visibility", R-06): FUN_0025A550, run each frame per view before the
//! instance and placement draws (FUN_0024BAA8 / FUN_00256A60), which then draw only its lists.
//!
//! - Camera outside the city bounds (FUN_00258D38): the lists are kept from the last frame.
//! - Inside: the camera's 40 m cell (FUN_00257C10). With a list for it (FUN_0025B168), unless the camera is more than
//!   the margin (10) above the cell's height and the height gate (+0x40, cleared by the session start's reset
//!   FUN_0025A460) is set, the **PVS path**: the cell's run
//!   lists (a delta cell merged with its x − 1 neighbour), each object kept when its bounding sphere is inside the six
//!   frustum planes (FUN_0039C830) and not occluded (FUN_0039E8E0); the fallback radius is then reset to +0x48 +
//!   (+0x44 − +0x48) · blend.
//! - Otherwise the **fallback**: the cells of a disc of that radius around the camera's cell (FUN_0025B3A8), each
//!   tested by its centre at height 0 with radius 40 · 0.70711 against the left, right and near planes only (the
//!   0x70000790 matrix, FUN_0025B4F8; its occluder test is off, DAT_006BDA75 = 0), add their members not yet listed
//!   that pass the sphere and occluder tests (FUN_0025B718 → FUN_0024A258), at most 399 instances and 3,000
//!   placements; then the radius adapts to the frame time (shrink by +0x711C after 5 slow frames, grow by +0x7120
//!   every 10 fast ones, within +0x44..+0x48).

use crate::occlusion::OccluderView;
use glam::{Vec3, Vec4};
use mc3_assets::pvs::{self, CityPvs, CELL_SIZE};

/// The two view slots of the PVS object (+0x64.. counts per view).
pub const VIEWS: usize = 2;
/// FUN_0025B718's caps: instances stop at 399 (it breaks when the count reaches 399), placements at 3,000.
pub const MAX_FALLBACK_INSTANCES: usize = 399;
pub const MAX_FALLBACK_PLACEMENTS: usize = 3000;
/// The car environment map's lists (+0xD04 instances, placements): their caps, the view depth they reach, and the
/// draw queue's size (FUN_00563998: manager +0xC4 < 0x80).
pub const MAX_ENV_INSTANCES: usize = 50;
pub const MAX_ENV_PLACEMENTS: usize = 100;
pub const ENV_DEPTH: f32 = 100.0;
pub const MAX_ENV_QUEUE: usize = 0x80;

/// The second culling context (DAT_700005A0 set): the car environment map's camera.
pub struct EnvView<'a> {
    pub planes: [Vec4; 6],
    /// The camera's position and z row: an object's view depth is (p − eye) · z.
    pub eye: Vec3,
    pub forward: Vec3,
    pub occluders: &'a OccluderView,
}

impl EnvView<'_> {
    fn lists(&self, s: Vec4) -> bool {
        sphere_visible(&self.planes, s) && (s.truncate() - self.eye).dot(self.forward).abs() < ENV_DEPTH && !self.occluders.occluded(s.truncate(), s.w)
    }
}

/// FUN_0039C830 / FUN_00531C20: the sphere is not more than its radius outside any of `planes` (inward unit
/// normals, n · x + w ≥ 0 inside).
pub fn sphere_visible(planes: &[Vec4], s: Vec4) -> bool {
    planes.iter().all(|p| p.truncate().dot(s.truncate()) + p.w >= -s.w)
}

/// FUN_0025B3A8: the disc of cells within `radius`: per row dz (centred), the half width in cells.
pub fn disc(radius: f32) -> Vec<(i32, i32)> {
    let n = (((radius + radius) / CELL_SIZE) as i32 - 1).min(100);
    (0..n.max(0))
        .map(|k| {
            let dz = k - (n - 1) / 2;
            let y = CELL_SIZE * dz as f32;
            let s = radius * radius - y * y;
            let half = if 0.0 < s { s.sqrt() } else { 0.0 };
            // Stored as bytes: (char)(int)(half / 40), (char)dz.
            ((half / CELL_SIZE) as i32 as i8 as i32, dz as i8 as i32)
        })
        .collect()
}

/// One view's state (the PVS object's per-view fields).
#[derive(Clone, Debug, Default)]
struct View {
    /// +0x1C / +0x2C: the disc and the radius it was built for.
    disc: Option<(f32, Vec<(i32, i32)>)>,
    /// +0x7104: the fallback radius; +0x7114: the frame counter.
    radius: f32,
    counter: i32,
    /// +0x84 / +0x1024: the visible instances and placements (PVS array indices).
    instances: Vec<u32>,
    placements: Vec<u32>,
    /// The car environment map's lists (PVS path only; the fallback leaves them empty).
    env_instances: Vec<u32>,
    env_placements: Vec<u32>,
    /// +0x34: the last update took the fallback.
    fallback: bool,
    /// The real time since the last PS2 frame, and which of `PS2_FRAME_MS` the next one measures.
    time: f32,
    late: bool,
}

/// A race frame on the PS2: two 50 Hz vblanks (DAT_0061C31C = 2).
const PS2_FRAME: f32 = 0.04;
/// What the EE timer gives for it (DAT_00618E58 · 1000): 40 ms give or take up to 0.2, so about every other frame
/// lies above the slow threshold of exactly 40 and none below the fast one of 34 (PCSX2, the live city behind the title,
/// 2026-12-20: 240 of 500 frames above). The port alternates.
const PS2_FRAME_MS: [f32; 2] = [39.99, 40.01];

pub struct CityVis {
    pub pvs: CityPvs,
    views: [View; VIEWS],
    /// `reset` has run.
    pub reset_done: bool,
}

impl CityVis {
    /// The PVS as the pack stores it.
    pub fn new(pvs: CityPvs) -> CityVis {
        let views = std::array::from_fn(|v| View { radius: pvs.radius[v], ..Default::default() });
        CityVis { pvs, views, reset_done: false }
    }

    /// FUN_0025A460, which FUN_002575F0 runs on the city manager at every session start (FUN_001A3AA8, the loading
    /// thread FUN_001AA2F8, the garage FUN_001A6470, the replay loads): per view the disc is freed (+0x1C / +0x24 /
    /// +0x2C = 10), the fallback flag and the blend cleared; the height gate +0x40 off; the radius bounds +0x44 / +0x48
    /// 650 / 1100, or 500 / 900 with two or more players outside a network game (session +0x4C ≥ 2, FUN_004B7218 =
    /// 0). The radius +0x7104 and the lists are left alone.
    pub fn reset(&mut self, split: bool) {
        for v in &mut self.views {
            v.disc = None;
            v.fallback = false;
        }
        self.pvs.blend = [0.0; 2];
        self.pvs.height_gate = false;
        self.reset_done = true;
        (self.pvs.radius_min, self.pvs.radius_max) = if split { (500.0, 900.0) } else { (650.0, 1100.0) };
    }

    /// The view's visible instances and placements (PVS array indices).
    pub fn visible(&self, view: usize) -> (&[u32], &[u32]) {
        let v = &self.views[view];
        (&v.instances, &v.placements)
    }

    /// Whether the view's last update took the fallback.
    pub fn fallback(&self, view: usize) -> bool {
        self.views[view].fallback
    }

    /// The view's fallback radius (+0x7104).
    pub fn radius(&self, view: usize) -> f32 {
        self.views[view].radius
    }

    /// FUN_0025A550 for `view` (< `VIEWS`): `planes` are the view's six frustum planes (left, right, bottom, top,
    /// near, far as `occlusion::frustum_planes`),
    /// `env` the car environment map's camera when the view draws one.
    pub fn update(&mut self, view: usize, eye: Vec3, planes: &[Vec4; 6], occluders: &OccluderView, env: Option<&EnvView>) {
        let pvs = &self.pvs;
        if !pvs.inside(eye) {
            return;
        }
        let (cx, cz) = pvs.cell_of(eye);
        let (height, mut list) = pvs.cell(cx, cz);
        if (height + pvs.margin < eye.y && pvs.height_gate) || !pvs.use_pvs {
            list = None;
        }
        let v = &mut self.views[view];
        v.instances.clear();
        v.placements.clear();
        // FUN_0025B200.
        v.env_instances.clear();
        v.env_placements.clear();
        let visible = |s: Vec4| sphere_visible(planes, s) && !occluders.occluded(s.truncate(), s.w);
        let decoded = list.and_then(|l| {
            let a = (l.instance_count & 0x7FFF) as usize;
            let (own_i, own_p) = (pvs::expand(&l.words[..a]), pvs::expand(&l.words[a..]));
            let (nb_i, nb_p) = match l.delta().then(|| pvs.cell(cx - 1, cz).1).flatten() {
                // The neighbour's first count is read unmasked (no delta cell's neighbour is a delta in the data).
                Some(n) => {
                    let a = (n.instance_count as usize).min(n.words.len());
                    (pvs::expand(&n.words[..a]), pvs::expand(&n.words[a..]))
                }
                None => (Vec::new(), Vec::new()),
            };
            (!(own_i.is_empty() && own_p.is_empty() && nb_i.is_empty() && nb_p.is_empty())).then(|| (pvs::merge(&own_i, &nb_i), pvs::merge(&own_p, &nb_p)))
        });
        match decoded {
            Some((inst, place)) => {
                for i in inst.into_iter().filter(|&i| i != 0xFFFF) {
                    let Some(&s) = pvs.instances.get(i as usize) else { continue };
                    if visible(s) {
                        v.instances.push(i as u32);
                    }
                    if v.env_instances.len() < MAX_ENV_INSTANCES && env.is_some_and(|e| e.lists(s)) {
                        v.env_instances.push(i as u32);
                    }
                }
                for i in place.into_iter().filter(|&i| i != 0xFFFF) {
                    let Some(s) = pvs.placements.get(i as usize).copied().flatten() else { continue };
                    if visible(s) {
                        v.placements.push(i as u32);
                    }
                    if v.env_placements.len() < MAX_ENV_PLACEMENTS && env.is_some_and(|e| e.lists(s)) {
                        v.env_placements.push(i as u32);
                    }
                }
                v.fallback = false;
                v.radius = pvs.radius_max + (pvs.radius_min - pvs.radius_max) * pvs.blend[view];
                v.counter = 0;
            }
            None => {
                v.fallback = true;
                if v.disc.as_ref().is_none_or(|d| d.0 != v.radius) {
                    v.disc = Some((v.radius, disc(v.radius)));
                }
                // FUN_0025B4F8: the left, right and near planes (the 0x70000790 rows) only.
                let side = [planes[0], planes[1], planes[4]];
                let r = CELL_SIZE * 0.70711;
                let (mut seen_i, mut seen_p) = (vec![false; pvs.instances.len()], vec![false; pvs.placements.len()]);
                for &(half, dz) in &v.disc.as_ref().unwrap().1 {
                    let z = cz + dz;
                    for x in cx - half..=cx + half {
                        if !sphere_visible(&side, pvs.cell_centre(x, z).extend(r)) {
                            continue;
                        }
                        // FUN_0025B718.
                        let c = z * pvs.width + x;
                        let Some((mi, mp)) = (0 <= c && c < pvs.cells).then(|| pvs.members.get(c as usize)).flatten() else { continue };
                        for &i in mi {
                            let i = i as usize;
                            if seen_i.get(i).copied().unwrap_or(true) {
                                continue;
                            }
                            if v.instances.len() == MAX_FALLBACK_INSTANCES {
                                break;
                            }
                            if visible(pvs.instances[i]) {
                                v.instances.push(i as u32);
                                seen_i[i] = true;
                            }
                        }
                        for &i in mp {
                            let i = i as usize;
                            if seen_p.get(i).copied().unwrap_or(true) {
                                continue;
                            }
                            if pvs.placements[i].is_some_and(visible) && v.placements.len() < MAX_FALLBACK_PLACEMENTS {
                                v.placements.push(i as u32);
                                seen_p[i] = true;
                            }
                        }
                    }
                }
            }
        }
    }

    /// The end of FUN_0025A550's fallback (0x25AE90): the radius follows the measured frame time.
    fn follow_frame(&mut self, view: usize, frame_ms: f32) {
        let (pvs, v) = (&self.pvs, &mut self.views[view]);
        if !v.fallback {
            return;
        }
        if pvs.slow_ms < frame_ms {
            v.counter += 1;
            if 5 <= v.counter {
                v.radius = (v.radius - pvs.shrink).max(pvs.radius_min);
            }
        } else if frame_ms < pvs.fast_ms {
            let fire = v.counter == 0 || {
                v.counter -= 1;
                v.counter == 0
            };
            if fire {
                v.counter = 10;
                v.radius = (v.radius + pvs.grow).min(pvs.radius_max);
            }
        }
    }

    /// Runs the radius rule for the PS2 frames in `dt` seconds of real time, after the view's `update`. Nothing
    /// takes the counter back between late frames, so a fallback shrinks to the lower bound within 1.5 s.
    pub fn advance(&mut self, view: usize, dt: f32) {
        // A hitch longer than this adds nothing: the radius is at its bound by then.
        self.views[view].time += dt.clamp(0.0, 4.0);
        while PS2_FRAME <= self.views[view].time {
            let v = &mut self.views[view];
            v.time -= PS2_FRAME;
            let ms = PS2_FRAME_MS[v.late as usize];
            v.late = !v.late;
            self.follow_frame(view, ms);
        }
    }

    /// The city parts the view's car environment map draws, as a mask over `instances`: pass 8 queues the placements
    /// (renderer slot 2) then the instances (slot 3) that have a mesh in slot +0x14, at most `MAX_ENV_QUEUE` objects.
    pub fn env_mask(&self, view: usize, instances: &[mc3_assets::Instance]) -> Vec<bool> {
        let mut parts: std::collections::HashMap<(u8, u32), Vec<usize>> = std::collections::HashMap::new();
        for (k, inst) in instances.iter().enumerate() {
            if let (true, Some(key)) = (inst.reflected, inst.pvs) {
                parts.entry(key).or_default().push(k);
            }
        }
        let v = &self.views[view];
        let mut on = vec![false; instances.len()];
        let queue = v.env_placements.iter().map(|&i| (1, i)).chain(v.env_instances.iter().map(|&i| (0, i)));
        for k in queue.filter_map(|key| parts.get(&key)).take(MAX_ENV_QUEUE).flatten() {
            on[*k] = true;
        }
        on
    }

    /// A draw mask over `instances` (a city scene's): a PVS object is drawn when the view lists it; anything else
    /// (the sky, the prop library, race props) always.
    pub fn mask(&self, view: usize, instances: &[mc3_assets::Instance]) -> Vec<bool> {
        let (vi, vp) = self.visible(view);
        let (mut on_i, mut on_p) = (vec![false; self.pvs.instances.len()], vec![false; self.pvs.placements.len()]);
        for &i in vi {
            on_i[i as usize] = true;
        }
        for &i in vp {
            on_p[i as usize] = true;
        }
        instances
            .iter()
            .map(|inst| match inst.pvs {
                Some((0, i)) => on_i.get(i as usize).copied().unwrap_or(true),
                Some((_, i)) => on_p.get(i as usize).copied().unwrap_or(true),
                None => true,
            })
            .collect()
    }

    /// The order the view draws `instances` in, as ranks: each pass walks the visible placements (renderer slot 2,
    /// FUN_00256A60) then the instances (slot 3, FUN_0024BAA8) in list order; `u32::MAX` for anything else.
    pub fn ranks(&self, view: usize, instances: &[mc3_assets::Instance]) -> Vec<u32> {
        let (vi, vp) = self.visible(view);
        let (mut rank_i, mut rank_p) = (vec![u32::MAX; self.pvs.instances.len()], vec![u32::MAX; self.pvs.placements.len()]);
        for (r, &p) in vp.iter().enumerate() {
            rank_p[p as usize] = r as u32;
        }
        for (r, &i) in vi.iter().enumerate() {
            rank_i[i as usize] = (vp.len() + r) as u32;
        }
        let of = |ranks: &[u32], i: u32| ranks.get(i as usize).copied().unwrap_or(u32::MAX);
        instances
            .iter()
            .map(|inst| match inst.pvs {
                Some((0, i)) => of(&rank_i, i as u32),
                Some((_, i)) => of(&rank_p, i as u32),
                None => u32::MAX,
            })
            .collect()
    }
}

/// The library prop each of `instances` draws (`…#prop<class>.<index>[~<part>]@…`, the tooling's library render
/// parts and their break parts), as an index into `lib.props`; None for anything else.
pub fn prop_parts(instances: &[mc3_assets::Instance], lib: &mc3_assets::prop::Library) -> Vec<Option<usize>> {
    let by_key: std::collections::HashMap<(u32, u32), usize> = lib.props.iter().enumerate().map(|(k, p)| ((p.class, p.index), k)).collect();
    instances
        .iter()
        .map(|inst| {
            let rest = inst.name.split("#prop").nth(1)?;
            let key = rest.split('@').next()?;
            let key = key.split('~').next()?;
            let (c, n) = key.split_once('.')?;
            by_key.get(&(c.parse().ok()?, n.parse().ok()?)).copied()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use mc3_assets::pvs::CellList;

    /// A 4 × 4 grid at the origin with one instance per cell centre and two placements, every cell listing them all.
    fn grid() -> CityPvs {
        let mut instances = Vec::new();
        let mut members = Vec::new();
        for z in 0..4 {
            for x in 0..4 {
                instances.push(Vec4::new(x as f32 * 40.0 + 20.0, 0.0, z as f32 * 40.0 + 20.0, 5.0));
                members.push((vec![(z * 4 + x) as u16], vec![]));
            }
        }
        CityPvs {
            bounds_min: Vec3::new(0.0, -100.0, 0.0),
            bounds_max: Vec3::new(160.0, 100.0, 160.0),
            cells: 16,
            width: 4,
            height: 4,
            origin: [0, 0],
            instances,
            placements: vec![Some(Vec4::new(60.0, 0.0, 60.0, 5.0)), Some(Vec4::new(100.0, 0.0, 20.0, 5.0))],
            has_cells: true,
            members,
            lists: vec![None; 16],
            blend: [0.0; 2],
            height_gate: true,
            radius_min: 650.0,
            radius_max: 1100.0,
            use_pvs: true,
            margin: 10.0,
            radius: [800.0; 2],
            shrink: 40.0,
            grow: 10.0,
            fast_ms: 34.0,
            slow_ms: 40.0,
        }
    }

    fn planes(eye: Vec3, at: Vec3) -> [Vec4; 6] {
        crate::occlusion::frustum_planes(Mat4::perspective_rh(1.2, 1.0, 0.5, 1600.0) * Mat4::look_at_rh(eye, at, Vec3::Y))
    }

    #[test]
    fn the_session_reset_sets_the_split_bounds() {
        let mut vis = CityVis::new(grid());
        vis.reset(true);
        assert_eq!((vis.pvs.radius_min, vis.pvs.radius_max, vis.pvs.height_gate), (500.0, 900.0, false));
        // The radius itself is not reset; a PVS frame then sets it to the upper bound.
        assert_eq!(vis.radius(0), 800.0);
        vis.reset(false);
        assert_eq!((vis.pvs.radius_min, vis.pvs.radius_max), (650.0, 1100.0));
    }

    #[test]
    fn disc_rows() {
        // 800 m: 39 rows, centred; the middle row 20 cells either side, the end rows 4.
        let d = disc(800.0);
        assert_eq!(d.len(), 39);
        assert_eq!(d[19], (20, 0));
        assert_eq!((d[0], d[38]), ((6, -19), (6, 19)));
        assert_eq!(disc(2100.0).len(), 100);
    }

    #[test]
    fn sphere_against_planes() {
        let p = planes(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO);
        assert!(sphere_visible(&p, Vec4::new(0.0, 0.0, -50.0, 1.0)));
        assert!(!sphere_visible(&p, Vec4::new(0.0, 0.0, 30.0, 1.0)));
        // Behind the camera but reaching past the near plane.
        assert!(sphere_visible(&p, Vec4::new(0.0, 0.0, 11.0, 2.0)));
    }

    #[test]
    fn the_environment_map_lists_by_its_own_camera() {
        let mut g = grid();
        // Cell (1, 1) lists every instance and both placements.
        g.lists[5] = Some(CellList { height: 0.0, instance_count: 2, placement_count: 1, words: vec![0xC000, 15, 0x4000] });
        let listed: Vec<u32> = pvs::expand(&[0xC000, 15]).into_iter().filter(|&i| i != 0xFFFF).map(|i| i as u32).collect();
        let mut vis = CityVis::new(g);
        let occ = OccluderView::default();
        let eye = Vec3::new(60.0, 5.0, 60.0);
        // The main camera sees nothing (it looks up); the map's looks along +x from x = −60.
        let up = crate::occlusion::frustum_planes(Mat4::perspective_rh(0.2, 1.0, 0.5, 1600.0) * Mat4::look_at_rh(eye, eye + Vec3::Y, Vec3::X));
        let from = Vec3::new(-60.0, 0.0, 60.0);
        let env = EnvView { planes: planes(from, from + Vec3::X), eye: from, forward: Vec3::NEG_X, occluders: &occ };
        vis.update(0, eye, &up, &occ, Some(&env));
        assert!(!vis.fallback(0) && vis.visible(0).0.is_empty());
        // Only the x = 20 column is nearer than 100 m along the view (x = 60 is 120 m away), in list order.
        let want: Vec<u32> = listed.into_iter().filter(|i| i % 4 == 0).collect();
        assert!(!want.is_empty());
        assert_eq!(vis.views[0].env_instances, want);
        assert!(vis.views[0].env_placements.is_empty());
        // The mask takes the objects' +0x14 parts only.
        let part = |index, reflected| mc3_assets::Instance { pass: Default::default(), mesh: 0, transform: Mat4::IDENTITY, name: String::new(), lod: None, rim_look: 0, parts: Vec::new(), sphere: None, pvs: Some((0, index)), reflected, states: Vec::new(), bone: None };
        assert_eq!(vis.env_mask(0, &[part(want[0], true), part(want[0], false), part(1, true)]), [true, false, false]);
        // Without the view's map, and in the fallback, the lists are empty.
        vis.update(0, eye, &up, &occ, None);
        assert!(vis.views[0].env_instances.is_empty());
        vis.update(0, Vec3::new(60.0, 50.0, 60.0), &up, &occ, Some(&env));
        assert!(vis.fallback(0) && vis.views[0].env_instances.is_empty());
    }

    #[test]
    fn pvs_cell_lists_what_it_names() {
        let mut g = grid();
        // Cell (1, 1) lists instances 4..6 (one run of three) and placement 1.
        g.lists[5] = Some(CellList { height: 0.0, instance_count: 1, placement_count: 1, words: vec![0x8004, 1] });
        // Cell (2, 1) is a delta against (1, 1): its 5 cancels the neighbour's, its 7 stays first and the neighbour's
        // 4 and 6 follow; the shared placement 1 cancels.
        g.lists[6] = Some(CellList { height: 0.0, instance_count: 0x8002, placement_count: 1, words: vec![5, 7, 1] });
        let mut vis = CityVis::new(g);
        let occ = OccluderView::default();
        // The planes of a camera far back on the row, looking +x: every listed sphere is ahead.
        let eye = Vec3::new(60.0, 5.0, 60.0);
        let p = planes(Vec3::new(-200.0, 5.0, 60.0), Vec3::new(400.0, 5.0, 60.0));
        vis.update(0, eye, &p, &occ, None);
        assert!(!vis.fallback(0));
        assert_eq!(vis.visible(0), (&[4u32, 5, 6][..], &[1u32][..]));
        // The PVS frame resets the fallback radius to +0x48 + (+0x44 − +0x48) · blend.
        assert_eq!(vis.radius(0), 1100.0);
        vis.update(0, Vec3::new(100.0, 5.0, 60.0), &p, &occ, None);
        assert_eq!(vis.visible(0), (&[7u32, 4, 6][..], &[][..]));
        // Above the cell's height + 10 with the gate set (as packed): the fallback (every cell in the disc ahead adds
        // its own instance).
        vis.update(0, Vec3::new(100.0, 50.0, 60.0), &p, &occ, None);
        assert!(vis.fallback(0));
        let (inst, _) = vis.visible(0);
        assert!(inst.len() > 3);
        // After the session start's reset the gate is off: the cell's list again, at any height.
        vis.reset(false);
        vis.update(0, Vec3::new(100.0, 50.0, 60.0), &p, &occ, None);
        assert!(!vis.fallback(0));
        assert_eq!(vis.visible(0).0, &[7u32, 4, 6][..]);
        // Outside the bounds: kept.
        let before = vis.visible(0).0.to_vec();
        vis.update(0, Vec3::new(-10.0, 5.0, 60.0), &p, &occ, None);
        assert_eq!(vis.visible(0).0, &before[..]);
    }

    #[test]
    fn fallback_radius_follows_the_frame_time() {
        let mut vis = CityVis::new(grid());
        let (occ, eye) = (OccluderView::default(), Vec3::new(60.0, 5.0, 60.0));
        let p = planes(Vec3::new(-200.0, 5.0, 60.0), Vec3::new(400.0, 5.0, 60.0));
        // Steady at 40 ms (two 50 Hz vblanks): 34 ≤ 40 ≤ 40, no change.
        for _ in 0..20 {
            vis.update(0, eye, &p, &occ, None);
            vis.follow_frame(0, 40.0);
        }
        assert_eq!(vis.radius(0), 800.0);
        // Slow frames: the fifth and every one after shrink by 40, down to 650.
        for k in 1..=4 {
            vis.update(0, eye, &p, &occ, None);
            vis.follow_frame(0, 60.0);
            assert_eq!(vis.radius(0), 800.0, "frame {k}");
        }
        vis.update(0, eye, &p, &occ, None);
            vis.follow_frame(0, 60.0);
        assert_eq!(vis.radius(0), 760.0);
        for _ in 0..10 {
            vis.update(0, eye, &p, &occ, None);
            vis.follow_frame(0, 60.0);
        }
        assert_eq!(vis.radius(0), 650.0);
        // Fast frames count the counter (15 after the slow ones) down; at 0 it grows by 10 and restarts at 10.
        for _ in 0..14 {
            vis.update(0, eye, &p, &occ, None);
            vis.follow_frame(0, 20.0);
        }
        assert_eq!(vis.radius(0), 650.0);
        vis.update(0, eye, &p, &occ, None);
            vis.follow_frame(0, 20.0);
        assert_eq!(vis.radius(0), 660.0);
        for _ in 0..10 {
            vis.update(0, eye, &p, &occ, None);
            vis.follow_frame(0, 20.0);
        }
        assert_eq!(vis.radius(0), 670.0);
    }

    #[test]
    fn objects_rank_in_list_order_placements_first() {
        let mut vis = CityVis::new(grid());
        vis.views[0].instances = vec![5, 2];
        vis.views[0].placements = vec![0];
        let part = |pvs| mc3_assets::Instance { pvs, ..Default::default() };
        let parts = [part(Some((0, 2))), part(Some((1, 0))), part(Some((0, 5))), part(Some((0, 3))), part(None)];
        assert_eq!(vis.ranks(0, &parts), [2, 0, 1, u32::MAX, u32::MAX]);
    }

    #[test]
    fn fallback_radius_shrinks_at_the_race_rate() {
        // As read from the running game with its PVS switched off: 1100 to 650 in about a second and a half.
        let mut vis = CityVis::new(grid());
        vis.views[0].radius = 1100.0;
        let (occ, eye) = (OccluderView::default(), Vec3::new(60.0, 5.0, 60.0));
        let p = planes(Vec3::new(-200.0, 5.0, 60.0), Vec3::new(400.0, 5.0, 60.0));
        let mut run = |seconds: f32| {
            for _ in 0..(seconds * 100.0) as i32 {
                vis.update(0, eye, &p, &occ, None);
                vis.advance(0, 0.01);
            }
            vis.radius(0)
        };
        assert_eq!(run(0.3), 1100.0);
        let mid = run(0.5);
        assert!(650.0 < mid && mid < 1100.0, "{mid}");
        assert_eq!(run(0.7), 650.0);
        assert_eq!(run(5.0), 650.0);
    }

    #[test]
    fn fallback_caps_and_skips_cells_behind() {
        let mut g = grid();
        // Every cell lists all 16 instances; the cap stops at 399 only with more, so check the walk's dedup.
        for m in g.members.iter_mut() {
            m.0 = (0..16).collect();
        }
        let mut vis = CityVis::new(g);
        let occ = OccluderView::default();
        let eye = Vec3::new(100.0, 5.0, 20.0);
        // Looking +x from cell (2, 0): instances behind the camera are culled by their own sphere test.
        let p = planes(eye, eye + Vec3::X);
        vis.update(0, eye, &p, &occ, None);
        let (inst, _) = vis.visible(0);
        let mut sorted = inst.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), inst.len());
        assert!(!inst.is_empty() && inst.iter().all(|&i| vis.pvs.instances[i as usize].x > 95.0));
    }
}

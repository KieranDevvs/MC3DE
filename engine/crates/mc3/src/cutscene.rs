//! Cutscene playback (F-51, cutscenes.md): the scene clock, its events and the cutscene camera.
//!
//! FUN_003122B0 runs once per frame while the scene's animation loaded (+0x10C1C): a parked blocking event runs
//! first and ends that update; otherwise each timed event not yet done whose time ≤ the scene time asks its blocking
//! query (vtable +8): non-zero parks it (+0xB0) and returns, else it runs. Then the actors update, the camera
//! (FUN_00313390) advances and samples, and the scene time grows by dt. Start (FUN_00312158) runs the startup events
//! and zeroes the time.
//!
//! Actors (cutscenes.md "Actors"): a `cast.ian` actor is a pedestrian-system instance; each update FUN_00314560
//! advances its phase like the camera's and hands the frame's values and its matrix (set by `ENTITYPOS`: the event's
//! matrix × the scene transform) to the instance (FUN_0045F890), whose draw poses the skeleton from the values with
//! FUN_00458C88 (root position = values 0..2) and places it by that matrix (FUN_00460350). [`Cutscene::actors`].

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use std::path::Path;

use anyhow::{Context, Result, bail};
use glam::Vec3;
use mc3_assets::anim1;
use mc3_assets::cutscene::{Event, parse_cast, parse_events};

/// A camera animation: per-frame values (position 0..2, Euler angles 3..5, focal length 6, aperture 7).
enum Frames {
    /// `cast.ian` frame data: FUN_003136A8's nearest frame over frames − 1.
    Ian(Vec<Vec<f32>>),
    /// An ANI1 curve (`cscamera.anim`) after load-time quantization; FUN_00457C38 picks the frame.
    Curve(anim1::Anim, Vec<Vec<f32>>),
}

impl Frames {
    fn len(&self) -> usize {
        match self {
            Frames::Ian(f) => f.len(),
            Frames::Curve(_, f) => f.len(),
        }
    }

    fn at(&self, phase: f32) -> &[f32] {
        match self {
            Frames::Ian(f) => &f[anim1::ian_frame_index(phase, f.len())],
            Frames::Curve(a, f) => &f[a.frame_index(phase)],
        }
    }
}

/// The cutscene camera's output: world position, rotation rows (x, y, z; it looks along −z) and the field of view
/// FUN_00313390 computes (degrees). The receiver FUN_0026C550 (installed at 0x26D028 as the scene camera's callback)
/// copies the matrix into the cutscene manager's camera (DAT_00615BC8 +4, a root camera FUN_0026D0D0 →
/// FUN_0031EC58: near 0.5, far 600, its vtable 0x625568 overriding only stubs) and sets its FOV +0x88 =
/// fov · 0.734867, the vertical FOV of the projection (`CAMERA_FOV_SCALE`, camera.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraView {
    pub position: Vec3,
    pub rows: [Vec3; 3],
    pub fov: f32,
}

impl CameraView {
    /// The manager's camera before any scene writes it (FUN_0031EC58): identity rows at the origin, FOV +0x88 = 65.
    pub fn root() -> CameraView {
        CameraView { position: Vec3::ZERO, rows: [Vec3::X, Vec3::Y, Vec3::Z], fov: 65.0 / CAMERA_FOV_SCALE }
    }
}

/// FUN_0026C550: camera FOV +0x88 = the cutscene fov × this.
pub const CAMERA_FOV_SCALE: f32 = 0.734867;
/// The cutscene manager's camera (FUN_0031EC58 root values): near +0x8C, far +0x90.
pub const CAMERA_NEAR: f32 = 0.5;
pub const CAMERA_FAR: f32 = 600.0;

pub struct Cutscene {
    pub name: String,
    events: Vec<Event>,
    done: Vec<bool>,
    parked: Option<usize>,
    time: f32,
    /// The `Data` animations by name (cast order).
    anims: Vec<(String, Option<Frames>)>,
    /// The cast's `Bookmarks` (+0x10C18, in frames) and how many were used (+0x10C14).
    bookmarks: Vec<f32>,
    bookmark: usize,
    /// The first `Data` entry of kind `CAMERA` (2).
    camera_data: Option<usize>,
    /// The camera's animation (index into `anims`) and its phase (+0x14 / +0x18).
    camera: Option<usize>,
    phase: f32,
    /// The scene transform (+0x10BE0): rotation rows and position.
    placement: ([Vec3; 3], Vec3),
    pub view: Option<CameraView>,
    /// The cast's entities: name, animation (index into `anims`) and phase, matrix (rotation rows, position).
    entities: Vec<Entity>,
    /// Set by the `ENDSCENE` event (the owner's listener slot +0x14).
    pub ended: bool,
    /// `GENERIC` event strings handed to the owner's listener (slot +0x10), oldest first.
    pub messages: Vec<String>,
}

struct Entity {
    name: String,
    anim: Option<usize>,
    phase: f32,
    matrix: ([Vec3; 3], Vec3),
}

/// One actor this frame: its entity name, the animation frame's values (`cast.ian`: 3 root + 3 per bone) and its world
/// matrix (rotation rows, row-vector convention, and position).
pub struct ActorView<'a> {
    pub name: &'a str,
    pub values: &'a [f32],
    pub rows: [Vec3; 3],
    pub position: Vec3,
}

/// A dedicated starter instance (the second pedestrian pool, +0xC0 = 1).
/// The scene releases it to idle, not to the walking polygon allocator.
pub struct StarterIdle {
    frames: Vec<Vec<i16>>,
    pub frame: usize,
    pub position: Vec3,
    pub rows: [Vec3; 3],
}

impl StarterIdle {
    pub fn load(tune: &Path, city: &str, name: &str, bones: usize) -> Result<Self> {
        let name = name.to_ascii_lowercase();
        anyhow::ensure!(name.contains("starter"), "not a starter");
        let group = if name.contains("_m") { "racestarter_mped01.cal" } else { "racestarter_fped01.cal" };
        let list = mc3_assets::overlay::read_to_string(tune.join("ped").join(city).join(group))?;
        let row = list.lines().map(|line| line.split_whitespace().collect::<Vec<_>>())
            .find(|w| w.first().is_some_and(|key| key.eq_ignore_ascii_case("idle"))).context("missing idle slot")?;
        anyhow::ensure!(row.len() >= 5 && row[2..5] == ["no", "yes", "no"], "unsupported starter idle flags");
        let file = tune.parent().context("missing asset root")?.join("ped/anim").join(format!("{}.anim", row[1].to_ascii_lowercase()));
        let anim = anim1::parse(&mc3_assets::overlay::read(file)?)?;
        anyhow::ensure!(!anim.frames.is_empty() && anim.values_per_frame >= 3 + bones * 3, "starter skeleton mismatch");
        // FUN_005B61D0: convert the CAL's ANI1 to the pedestrian clip representation.
        let frames = anim.frames.iter().map(|f| f[..3 + bones * 3].iter().enumerate().map(|(i, &v)| {
            let scale = if i < 3 { 50.0 } else { std::f32::consts::PI };
            (v * 32767.0 / scale) as i32 as i16
        }).collect()).collect();
        Ok(Self { frames, frame: 0, position: Vec3::ZERO, rows: [Vec3::X, Vec3::Y, Vec3::Z] })
    }

    // FUN_00460350 at 0x4606E0..7A8 saves the posed root's world Z and translation
    // less its local animated height (0x458D60..84, 0x460738..44). FUN_0045FA50 flattens and reverses Z for type 1.
    pub fn place(&mut self, world: glam::Mat4, root: glam::Mat4) {
        let world_root = world * root;
        self.position = world_root.w_axis.truncate();
        self.position.y -= root.w_axis.y;
        if self.position.y.abs() < 0.0001 { self.position.y = 0.0; }
        let facing = -world_root.z_axis.truncate() * Vec3::new(1.0, 0.0, 1.0);
        self.rows = crate::peds::rows(facing);
    }

    pub fn advance(&mut self) {
        self.frame += 1;
        if self.frame >= self.frames.len() { self.frame = usize::from(self.frames.len() > 1); }
    }

    pub fn pose(&self, skin: &mc3_assets::skin::Skin) -> Result<Vec<glam::Mat4>> {
        let raw = &self.frames[self.frame];
        let root = Vec3::new(raw[0] as f32, raw[1] as f32, raw[2] as f32) * crate::peds::ROOT_SCALE;
        let rotations: Vec<_> = raw[3..].chunks_exact(3).map(|r| crate::peds::bone_rotation(r[0], r[1], r[2])).collect();
        skin.pose_rotations(root, &rotations)
    }
}

/// The `rider.ppf` slot of a rider name in `tune/vehicle/customdata/customriders.txt` (`riders { name count … }`: the
/// slots are the names' counts in order; the race starters are slots 56..69, e.g. `DETstarter02_m` = 62, F-51).
pub fn rider_slot(customriders: &str, name: &str) -> Option<usize> {
    let mut slot = 0;
    let mut words = customriders.split_whitespace().skip_while(|w| *w != "{").skip(1);
    while let (Some(n), Some(c)) = (words.next(), words.next()) {
        if n == "}" {
            break;
        }
        if n.eq_ignore_ascii_case(name) {
            return Some(slot);
        }
        slot += c.parse::<usize>().ok()?;
    }
    None
}

/// Whether a shader template's first PS2 pass overwrites with the texel colour whatever its alpha: `ps2blend 0 0 As Cs
/// 0` ((0 − 0)·As + Cs) with `alphafunc always`, as every rider template except `rider_visor_normal` /
/// `rider_stealth` and the helmets (default alpha test) and `ped.shadert` (shaderlib). Such a model draws opaque
/// (`Pass::Opaque`); the texture alpha only weights a later pass (`rider_*`'s `skinned_fresnel`, `mc3_render::rider`).
pub fn first_pass_opaque(template: &str) -> bool {
    let mut ps2 = false;
    let (mut blend, mut always) = (false, false);
    for line in template.lines().map(|l| l.split(';').next().unwrap_or("").trim()) {
        match line {
            "#if PS2" => ps2 = true,
            "nextpass" | "#else" | "#endif" if ps2 => break,
            _ if ps2 => {
                let w: Vec<&str> = line.split_whitespace().collect();
                if w.first() == Some(&"ps2blend") {
                    blend = w[1..] == ["0", "0", "As", "Cs", "0"];
                }
                if w.first() == Some(&"alphafunc") {
                    always = w.get(1) == Some(&"always");
                }
            }
            _ => {}
        }
    }
    blend && always
}

/// A shader template's first PS2 pass colour scale for a skinned draw (VU program 1's MSCAL 8, program 9: min(rig, 1)
/// × mem 42; vu1.md "Program 1") in PS2 units (1 = 0x80): mem 42 / 128 with mem 42 = the stored basecolor (the neutral
/// instance colour), × 128 / 255 unless `texcombine modulate2x` (`mc3_render::lighting::mem42`). A pass without a
/// `basecolor` line is taken at 255 (GU-127).
/// Each of a template's first two PS2 passes' `texcombine modulate2x` (the rider classes' mem 42 scale, F-19).
pub fn pass_modulate2x(template: &str) -> [bool; 2] {
    let (mut ps2, mut pass, mut out) = (false, 0, [false; 2]);
    for line in template.lines().map(|l| l.split(';').next().unwrap_or("").trim()) {
        match line {
            "#if PS2" => ps2 = true,
            "#else" | "#endif" if ps2 => break,
            "nextpass" if ps2 => {
                pass += 1;
                if pass > 1 {
                    break;
                }
            }
            _ if ps2 => {
                let w: Vec<&str> = line.split_whitespace().collect();
                if w.first() == Some(&"texcombine") {
                    out[pass] = w.get(1) == Some(&"modulate2x");
                }
            }
            _ => {}
        }
    }
    out
}

pub fn first_pass_lit_scale(template: &str) -> Vec3 {
    let mut ps2 = false;
    let (mut base, mut twice) = ([255u8; 4], false);
    for line in template.lines().map(|l| l.split(';').next().unwrap_or("").trim()) {
        match line {
            "#if PS2" => ps2 = true,
            "nextpass" | "#else" | "#endif" if ps2 => break,
            _ if ps2 => {
                let w: Vec<&str> = line.split_whitespace().collect();
                match w.first() {
                    Some(&"texcombine") => twice = w.get(1) == Some(&"modulate2x"),
                    Some(&"basecolor") => {
                        for (k, v) in w[1..].iter().take(4).enumerate() {
                            base[k] = v.parse().unwrap_or(255);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    mc3_render::lighting::mem42(base, [0xFF, 0xFF, 0xFF, 0x80], twice).truncate() / 128.0
}

/// FUN_0026CD48 → FUN_002410D8: the scene's rotation from a direction: z = −normalize(dir), x = normalize(z.z, 0,
/// −z.x), y = z × x.
pub fn placement(position: Vec3, direction: Vec3) -> ([Vec3; 3], Vec3) {
    let z = -direction.normalize_or_zero();
    let x = Vec3::new(z.z, 0.0, -z.x).normalize_or_zero();
    ([x, z.cross(x), z], position)
}

impl Cutscene {
    /// FUN_00312478(scene, name, …, curve_data): `cast.cs`, then the animations (`curve_data`: the per-actor ANI1
    /// `.anim` files; otherwise the cast-wide `cast.ian`, which the game's only caller FUN_0026CC48 always asks for),
    /// then `events.cs`. A failed animation load leaves the scene unplayable (+0x10C1C cleared): an error here.
    pub fn load(dir: &Path, curve_data: bool) -> Result<Cutscene> {
        let read = |f: &str| mc3_assets::overlay::read_to_string(dir.join(f)).with_context(|| format!("{}/{f}", dir.display()));
        let cast = parse_cast(&read("cast.cs")?)?;
        let events = parse_events(&read("events.cs")?)?;
        let mut anims: Vec<(String, Option<Frames>)> = cast.data.iter().map(|(_, n)| (n.clone(), None)).collect();
        if curve_data {
            for (name, frames) in &mut anims {
                let file = dir.join(format!("{}.anim", name.to_ascii_lowercase()));
                if let Ok(bytes) = mc3_assets::overlay::read(&file) {
                    let a = anim1::parse(&bytes).with_context(|| file.display().to_string())?;
                    let q = a.quantized_frames();
                    *frames = Some(Frames::Curve(a, q));
                }
            }
        } else {
            let ian = mc3_assets::overlay::read(dir.join("cast.ian")).with_context(|| format!("{}: no cast.ian (the game's loader fails)", dir.display()))?;
            let ian = anim1::parse_ian(&ian)?;
            let mut first = 0;
            for (k, count) in ian.counts.iter().enumerate() {
                if let Some((_, frames)) = anims.get_mut(k) {
                    *frames = Some(Frames::Ian(ian.frames.iter().map(|f| f[first..first + count].to_vec()).collect()));
                }
                first += count;
            }
        }
        if anims.iter().any(|(_, f)| f.as_ref().is_some_and(|f| f.len() == 0)) {
            bail!("{}: an empty animation", dir.display());
        }
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let done = vec![false; events.len()];
        let mut scene = Cutscene {
            name,
            events,
            done,
            parked: None,
            time: 0.0,
            bookmarks: cast.bookmarks.clone(),
            bookmark: 0,
            camera_data: cast.data.iter().position(|(k, _)| k.eq_ignore_ascii_case("CAMERA")),
            anims,
            camera: None,
            phase: 0.0,
            placement: ([Vec3::X, Vec3::Y, Vec3::Z], Vec3::ZERO),
            view: None,
            entities: Vec::new(),
            ended: false,
            messages: Vec::new(),
        };
        scene.start();
        Ok(scene)
    }

    /// FUN_00312000 / 30 (FUN_003DF628): the length of the cast's camera animation (the first `Data` entry of kind
    /// 2) in seconds: its frame count / 30.
    pub fn camera_length(&self) -> f32 {
        self.camera_data.and_then(|k| self.anims[k].1.as_ref()).map_or(0.0, |f| f.len() as f32 / 30.0)
    }

    /// The scene still has camera to play.
    pub fn plays(&self) -> bool {
        !self.ended && self.time < self.camera_length()
    }

    /// The skip FUN_00311F40: on to the next bookmark, unless the scene is past it: the time, and the camera's and
    /// every actor's phase (FUN_00312238: bookmark / the camera's frames). False with none left.
    pub fn skip(&mut self) -> bool {
        let Some(&frame) = self.bookmarks.get(self.bookmark) else { return false };
        self.bookmark += 1;
        if frame / 30.0 < self.time {
            return false;
        }
        self.time = frame / 30.0;
        let phase = frame / (self.camera_length() * 30.0).max(1.0);
        self.phase = phase;
        for e in &mut self.entities {
            e.phase = phase;
        }
        true
    }

    /// FUN_0026CD48: place the scene (a race cutscene's `Pos` / `EndPos` direction, cutscenes.md).
    /// The game places the scene before the manager starts it (FUN_0026CFE8 → FUN_00312158), so the startup events
    /// (`ENTITYPOS` takes the scene transform) run again here.
    pub fn place(&mut self, position: Vec3, direction: Vec3) {
        self.placement = placement(position, direction);
        self.start();
    }

    /// FUN_00312158: clear the done flags, run the startup events, time 0.
    fn start(&mut self) {
        self.done.iter_mut().for_each(|d| *d = false);
        for k in 0..self.events.len() {
            if self.events[k].time.is_none() {
                self.execute(k);
            }
        }
        self.time = 0.0;
    }

    fn execute(&mut self, k: usize) {
        self.done[k] = true;
        let e = &self.events[k];
        match e.kind.to_ascii_uppercase().as_str() {
            // FUN_00314C30 → FUN_00313298: the camera's animation, phase 0.
            "CAMERA" => {
                if let Some(anim) = e.field("Anim") {
                    self.camera = self.anims.iter().position(|(n, f)| n.eq_ignore_ascii_case(anim) && f.is_some());
                    self.phase = 0.0;
                }
            }
            // FUN_00314D68: the event's matrix (Orientation → FUN_00240040, Position) × the scene transform → the
            // actor's vt+0x24.
            "ENTITYPOS" => {
                let v = |k: &str| {
                    let f: Vec<f32> = e.field(k).unwrap_or_default().split_whitespace().filter_map(|x| x.parse().ok()).collect();
                    Vec3::new(f.first().copied().unwrap_or(0.0), f.get(1).copied().unwrap_or(0.0), f.get(2).copied().unwrap_or(0.0))
                };
                let rows = crate::camfx::euler_rows(v("Orientation"));
                let (p, t) = self.placement;
                let mul = |r: Vec3| r.x * p[0] + r.y * p[1] + r.z * p[2];
                let matrix = (rows.map(mul), mul(v("Position")) + t);
                let name = e.field("Entity").unwrap_or_default().to_string();
                self.entity(&name).matrix = matrix;
            }
            // FUN_00314C60: the actor's vt+0x20(anim) starts it (phase 0).
            "ENTITYANIM" => {
                let name = e.field("Entity").unwrap_or_default().to_string();
                let anim = e.field("Anim").and_then(|a| self.anims.iter().position(|(n, f)| n.eq_ignore_ascii_case(a) && f.is_some()));
                let entity = self.entity(&name);
                entity.anim = anim;
                entity.phase = 0.0;
            }
            "ENDSCENE" => self.ended = true,
            "GENERIC" => self.messages.push(e.field("EventString").unwrap_or_default().to_string()),
            _ => {}
        }
    }

    /// FUN_003122B0 with dt (DAT_00618E20).
    pub fn update(&mut self, dt: f32) {
        if let Some(k) = self.parked.take() {
            self.execute(k);
            return;
        }
        for k in 0..self.events.len() {
            let Some(t) = self.events[k].time else { continue };
            if self.done[k] || t > self.time {
                continue;
            }
            if self.events[k].blocks() {
                self.parked = Some(k);
                return;
            }
            self.execute(k);
        }
        // FUN_00314560 per actor: phase += dt / (frames / 30), clamped to 0..1.
        for i in 0..self.entities.len() {
            if let Some(frames) = self.entities[i].anim.and_then(|a| self.anims[a].1.as_ref()) {
                let n = frames.len() as f32;
                let e = &mut self.entities[i];
                e.phase = (e.phase + dt / (n / 30.0)).clamp(0.0, 1.0);
            }
        }
        self.update_camera(dt);
        self.time += dt;
    }

    fn entity(&mut self, name: &str) -> &mut Entity {
        let k = match self.entities.iter().position(|e| e.name.eq_ignore_ascii_case(name)) {
            Some(k) => k,
            None => {
                self.entities.push(Entity { name: name.to_string(), anim: None, phase: 0.0, matrix: self.placement });
                self.entities.len() - 1
            }
        };
        &mut self.entities[k]
    }

    /// The animated actors this frame (FUN_00314560's frame pick, FUN_003136A8).
    pub fn actors(&self) -> Vec<ActorView<'_>> {
        self.entities
            .iter()
            .filter_map(|e| {
                let frames = self.anims[e.anim?].1.as_ref()?;
                Some(ActorView { name: &e.name, values: frames.at(e.phase), rows: e.matrix.0, position: e.matrix.1 })
            })
            .collect()
    }

    /// FUN_00313390: phase += dt / (frames / 30) clamped to 0..1, the frame's position and Euler angles (FUN_00240040)
    /// times the scene transform (FUN_0023E2B8), fov = 2·atan((aperture / 2) / (focal · 0.03937)).
    fn update_camera(&mut self, dt: f32) {
        let Some(frames) = self.camera.and_then(|c| self.anims[c].1.as_ref()) else { return };
        self.phase = (self.phase + dt / (frames.len() as f32 / 30.0)).clamp(0.0, 1.0);
        let v = frames.at(self.phase);
        let rows = crate::camfx::euler_rows(Vec3::new(v[3], v[4], v[5]));
        let (p, t) = self.placement;
        let mul = |r: Vec3| r.x * p[0] + r.y * p[1] + r.z * p[2];
        let fov = ((v[7] * 0.5) / (v[6] * 0.03937)).atan() * 2.0 * 57.29578;
        self.view = Some(CameraView { position: mul(Vec3::new(v[0], v[1], v[2])) + t, rows: rows.map(mul), fov });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hand-over's camera without a played scene (FUN_0031EC58): at the origin, looking along −z, 65° vertical.
    #[test]
    fn the_managers_camera_starts_as_the_root_camera() {
        let v = CameraView::root();
        assert_eq!((v.position, -v.rows[2], v.rows[1]), (Vec3::ZERO, -Vec3::Z, Vec3::Y));
        assert!((v.fov * CAMERA_FOV_SCALE - 65.0).abs() < 1e-4);
    }

    #[test]
    fn rider_templates_draw_their_first_pass_opaque() {
        let cloth = "inputs\n0 TEXTURE color\nendinputs\n#if PS2\nlighting dir\nps2blend 0 0 As Cs 0\n;basecolor 1\nalphafunc always\n\nnextpass\nps2blend Cs Cd As Cd 0\n#else\nd3dblend one zero\n#endif\n";
        assert!(first_pass_opaque(cloth));
        assert!(!first_pass_opaque(&cloth.replace("alphafunc always", "")));
        assert!(!first_pass_opaque(&cloth.replace("ps2blend 0 0 As Cs 0", "ps2blend Cs Cd As Cd 0")));
        let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/shaderlib");
        if let Ok(t) = mc3_assets::fs::read_to_string(lib.join("rider_cloth.shadert")) {
            assert!(first_pass_opaque(&t));
            assert!(!first_pass_opaque(&mc3_assets::fs::read_to_string(lib.join("rider_visor_normal.shadert")).unwrap()));
        }
    }

    #[test]
    fn pass_modulate2x_reads_both_passes() {
        let t = "#if PS2\ntexcombine modulate\nnextpass\ntexcombine modulate2x\n#else\ntexcombine modulate2x\n#endif\n";
        assert_eq!(pass_modulate2x(t), [false, true]);
        assert_eq!(pass_modulate2x("#if PS2\ntexcombine modulate2x\n#endif\n"), [true, false]);
    }

    #[test]
    fn first_pass_lit_scale_is_mem_42_over_128() {
        let t = "#if PS2\nlighting dir\ntexcombine modulate\nbasecolor 255 255 255 255\nnextpass\ntexcombine modulate2x\nbasecolor 22 22 22 127\n#else\n#endif\n";
        // 255 under the neutral instance colour, × 128 / 255 under modulate: 1.
        assert!((first_pass_lit_scale(t) - Vec3::ONE).length() < 1e-6);
        // modulate2x keeps 255: × 255 / 128; only the first pass counts.
        assert_eq!(first_pass_lit_scale(&t.replace("texcombine modulate\n", "texcombine modulate2x\n")), Vec3::splat(255.0 / 128.0));
        // basecolor 128 under modulate2x: 1; a missing basecolor is 255.
        assert_eq!(first_pass_lit_scale("#if PS2\ntexcombine modulate2x\nbasecolor 128 64 0 255\n#endif\n"), Vec3::new(128.0, 64.0, 0.0) / 128.0);
        assert_eq!(first_pass_lit_scale("#if PS2\ntexcombine modulate2x\n#endif\n"), Vec3::splat(255.0 / 128.0));
    }

    #[test]
    fn released_starter_uses_the_city_idle_and_leaves_all_views() {
        use crate::peds::Zone;
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        if !assets.join("tune/ped").dir_on_disk() { return; }
        let skin = mc3_assets::skin::Skin::load(assets.join("../engine/riders/rider_62.glb"));
        for city in ["sd", "atlanta", "detroit", "tokyo"] {
            for name in ["DETstarter02_m", "SANstarter00_f"] {
                let mut idle = StarterIdle::load(&assets.join("tune"), city, name, 34).unwrap();
                if let Ok(skin) = &skin {
                    assert!(idle.pose(skin).unwrap().iter().all(|m| m.is_finite()));
                }
                idle.place(glam::Mat4::from_translation(Vec3::new(10.0, 0.00001, 150.0)),
                    glam::Mat4::from_translation(Vec3::Y * 0.95535));
                assert_eq!(idle.position, Vec3::new(10.0, 0.0, 150.0));
                assert_eq!(idle.rows[2], -Vec3::Z);
                let near = Zone::new(Vec3::X * 10.0, Vec3::Z);
                let far = Zone::new(Vec3::X * 500.0, Vec3::Z);
                assert!(Zone::retains(&[far, near], idle.position));
                assert!(!Zone::retains(&[far], idle.position));
                idle.frame = idle.frames.len() - 1;
                idle.advance();
                assert_eq!(idle.frame, 1);
            }
        }
    }

    #[test]
    fn rider_slots_follow_the_custom_rider_counts() {
        let text = "riders\n{\n\tcjrider 3\n\tcoprider 6\n\tATLstarter00_f 1\n\tDETstarter02_m 1\n}\n";
        assert_eq!(rider_slot(text, "cjrider"), Some(0));
        assert_eq!(rider_slot(text, "ATLstarter00_f"), Some(9));
        assert_eq!(rider_slot(text, "detstarter02_m"), Some(10));
        assert_eq!(rider_slot(text, "nobody"), None);
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/vehicle/customdata/customriders.txt");
        if let Ok(t) = mc3_assets::fs::read_to_string(shipped) {
            assert_eq!(rider_slot(&t, "DETstarter02_m"), Some(62));
        }
    }

    #[test]
    fn placement_faces_the_direction() {
        let (r, p) = placement(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 0.0, -2.0));
        assert_eq!(p, Vec3::new(1.0, 2.0, 3.0));
        assert!((r[2] - Vec3::Z).length() < 1e-6 && (r[0] - Vec3::X).length() < 1e-6 && (r[1] - Vec3::Y).length() < 1e-6);
        let (r, _) = placement(Vec3::ZERO, Vec3::X);
        assert!((r[2] + Vec3::X).length() < 1e-6 && (r[1] - Vec3::Y).length() < 1e-6);
    }

    /// The shipped `racestart_13l_puffy_2c_1` plays from its `cast.ian`: events, camera and end (data present only).
    #[test]
    fn plays_a_shipped_cutscene() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/cutscene/racestart_13l_puffy_2c_1");
        if !dir.dir_on_disk() {
            return;
        }
        let mut cs = Cutscene::load(&dir, false).unwrap();
        cs.update(1.0 / 60.0);
        let v = cs.view.expect("camera");
        assert!((v.fov - 54.4).abs() < 6.0 && v.position.is_finite(), "{v:?}");
        let mut frames = 1;
        while !cs.ended && frames < 60 * 60 {
            cs.update(1.0 / 60.0);
            frames += 1;
        }
        assert!(cs.ended);
        assert_eq!(cs.messages, vec!["SwitchCamera".to_string()]);
        // EndScene at 15.466667 s: reached on the update whose time passes it, run on the next.
        assert!((frames as f32 / 60.0 - 15.5).abs() < 0.05, "{frames}");
        // The starter: 105 values per frame (3 + 34 rider bones × 3), placed at the scene's origin.
        let mut cs2 = Cutscene::load(&dir, false).unwrap();
        cs2.update(1.0 / 60.0);
        let actors = cs2.actors();
        assert_eq!(actors.len(), 1);
        assert_eq!(actors[0].name, "DETstarter02_m");
        assert_eq!(actors[0].values.len(), 105);
        assert_eq!(actors[0].position, Vec3::ZERO);
        drop(actors);
        // Placed: the actor's matrix takes the scene transform (the game starts the scene after placing it).
        cs2.place(Vec3::new(271.694, 0.0, -720.654), Vec3::new(-5.0, 0.0, 0.0));
        assert_eq!(cs2.actors()[0].position, Vec3::new(271.694, 0.0, -720.654));
        // Curve data (the per-actor `.anim` path) loads too.
        Cutscene::load(&dir, true).unwrap();
    }

    /// The skip over a shipped scene's bookmarks (skipped without the exported data): forward to each, never back.
    #[test]
    fn the_skip_goes_to_the_next_bookmark() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/cutscene");
        let Ok(dirs) = mc3_assets::fs::read_dir(&root) else { return };
        let Some(mut scene) = dirs.flatten().filter_map(|d| Cutscene::load(&d.path(), false).ok()).find(|c| c.bookmarks.first().is_some_and(|b| 0.0 < *b) && 0.0 < c.camera_length()) else { return };
        let first = scene.bookmarks[0];
        assert!(scene.skip());
        assert_eq!(scene.time, first / 30.0);
        assert!((scene.phase - first / 30.0 / scene.camera_length()).abs() < 1e-5);
        scene.bookmark = 0;
        scene.time += 1.0;
        let time = scene.time;
        assert!(!scene.skip());
        assert_eq!(scene.time, time);
        scene.bookmark = scene.bookmarks.len();
        assert!(!scene.skip());
    }
}

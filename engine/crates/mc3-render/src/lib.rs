//! MC3DE renderer on wgpu (Vulkan, DX12, Metal, OpenGL). Draws [`mc3_assets::Scene`]s with the city material
//! model (simple / window / detail layers) in one pass per primitive, instanced per placed mesh.
//!
//! A renderer holds several models (`add_model`): static ones (a city) and dynamic ones (a car) whose instance
//! transforms are replaced each frame with `set_instances`.

use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use mc3_assets::{Layer, Pass, Scene};
use wgpu::util::DeviceExt;

/// The frame's depth: 16-bit as the game's PSMZ16S Z buffer (GU-181, `zbuf`); every main-view matrix that draws into it
/// goes through `zbuf::frame_depth`.
pub use zbuf::DEPTH_FORMAT;
/// The car environment map's format: PSMCT32 (FUN_00561540's 32-bit colour target), stored as raw bytes.
const ENV_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub mod envmap;
pub mod fbglow;
pub mod lighting;
mod motion;
pub mod panel;
pub mod rider;
pub mod enhance;
pub mod headlight;
pub mod sos;
pub mod sun;
pub mod trails;
pub mod ui;
pub mod zbuf;

/// Per-frame parameters: cameras, fog and the clear colour (city variant from its .parfileio / skyhat tune).
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub view_proj: Mat4,
    /// Projection * view without translation, for the sky hat.
    pub sky_view_proj: Mat4,
    pub camera_pos: glam::Vec3,
    pub fog_color: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
    /// Maximum fog amount (0 = fog off).
    pub fog_max: f32,
    pub clear_color: [f32; 3],
    /// Full-screen colour filter (`tune/effects/<city>_<time>_<weather>.mccolorfilter`): RGB 0..1 and the blend
    /// factor (GS As / 128). Alpha 0 = not drawn.
    pub color_filter: [f32; 4],
    /// Game clock in seconds (DAT_0070E524): drives shader waveforms such as the light-card UV scroll.
    pub time: f32,
    /// The player car's object light rig (vu1.md "Lighting"): three directions (light → object), three colours and
    /// the ambient, for the carpaint passes. None: the carpaint keeps the vertex colour.
    pub car_rig: Option<([[f32; 3]; 3], [[f32; 3]; 3], [f32; 3])>,
    /// The cars' damage zone tables (VU mem 792..807 `.w`, uploaded by every car's draw FUN_002FD2E8): table `s` is
    /// the car of the models marked with dent slot `s` (`Renderer::set_model_dent`), min(dent_k · 1.25, 1) / 255 for
    /// zone k. Scales each carpaint vertex's dent vector (damage.md "Deformation"). Zeros: no deformation.
    pub car_dent: [[f32; 16]; DENT_TABLES],
    /// The overlay models' projection × view (a HUD element drawn over the frame with its own viewport, e.g. the
    /// 3D arrow, hud.md "3D arrow"): drawn after the scene into a cleared depth buffer. None: not drawn.
    pub overlay_view_proj: Option<Mat4>,
    /// The overlay pass's light rig, in `car_rig`'s layout, for its rig-lit materials (the 3D arrow: the HUD's
    /// immediate-mode lights through VU program 18, hud.md "3D arrow"). None: no rig.
    pub overlay_rig: Option<([[f32; 3]; 3], [[f32; 3]; 3], [f32; 3])>,
    /// The car environment map this view draws before its scene (`envmap`, vu1.md "The environment map"); the cars'
    /// `__envmap__` passes sample it. None: not drawn, and those passes are skipped.
    pub env_map: Option<envmap::EnvMap>,
    /// The frame-buffer glow (`fbglow`, R-15) run over this view after its scene: only with one view (the view
    /// draw FUN_005116C0 calls FUN_001CD4B0 only while the session's local player count is 1). None: not drawn.
    pub fb_glow: Option<fbglow::FbGlow>,
    /// The sun (`sun`, FUN_0024FFB0 at 0x511D48, R-15), drawn after the glow lists and the sparks and before the layers
    /// marked `set_after_sun`: only with one view (the call is behind the same player-count test as the glow) and
    /// once `set_sun_texture` gave `fx_hlight_glow`. None: not drawn.
    pub sun: Option<sun::SunDraw>,
    /// The sense-of-speed effect (`sos`, R-16): the `mcSenseOfSpeed` renderer's draw (slot 14, pass 0x80, after the
    /// colour filter and before the cars' pass 0x100): only with one view covering the frame (FUN_001DC108 returns
    /// with more than one local player). None: not drawn.
    pub sense_of_speed: Option<sos::SosDraw>,
    /// The sky hat's base colour (render state 0x80, mem 42) as a factor on its RGB: [`sky_base_scale`]. Applied to
    /// every draw of the sky hat (the main view, phase 4's mirrored sky and the car environment map), which all go
    /// through FUN_0025C1E8.
    pub sky_base: f32,
    /// The view's vertical angle in degrees (DAT_0070E50C +0x19C), which the rider classes' reflection scale follows
    /// (FUN_003B5F50, `rider::fov_factor`). 65 (factor 1) unless the camera sets it.
    pub fov: f32,
    /// The fraction of the frame's height the game's picture covers (the garage's letterbox, which the projection's y
    /// row carries): the texgen inputs are taken in the picture's clip space, as the PS2 draws the picture full height.
    pub picture: f32,
}

/// FUN_0025C1E8 (the sky hat draw): in rainy weather (session DAT_00619B10 +0x8 = 2, the index into "clear",
/// "cloudy", "rainy" at 0x619B58) it sets the base colour 0x80 to v | v << 8 | v << 16 | 0x80000000 with
/// v = (int)((flash · 0.5 + 0.5) · 255) & 0xFF, flash = FUN_0025BFF8 (always 0 in the shipped game, GU-08); otherwise
/// the base stays 0x80FFFFFF. FUN_002AD1D8 makes mem 42 = base × instance (0x98 = 0x80FFFFFF here), RGB × 128 / 255:
/// so the sky's RGB is scaled by v / 255 against the neutral 0xFF.
pub fn sky_base_scale(weather: u32, flash: f32) -> f32 {
    if weather != 2 {
        return 1.0;
    }
    (((flash * 0.5 + 0.5) * 255.0) as i32 & 0xFF) as f32 / 255.0
}

/// The alpha of the colour the main view draws the sky hat with (FUN_0025BF50 passes the sky object's +0x100 =
/// (1, 1, 1, 0.5) in all 36 city packs): state 0x98's alpha is (127 + 1) >> 1 = 0x40, half the PS2's 1.0, so the sky
/// leaves half its texture alpha in the frame, below phase 4's 0x80 test. The mirrored sky (0x561EDC) and the
/// environment map (0x56354C) pass (1, 1, 1, 1).
const SKY_ALPHA: f32 = 64.0 / 128.0;

/// −K of the city's textures under the PS2 look: their TEX1's −4 and the detail bias DAT_0070FBE4 the bind FUN_002B8718
/// adds, −3.5 with one local player and 0.5 in split screen (FUN_00257660, GU-194; TEX1 K −7.5 read live).
fn ps2_lod_offset(single: bool) -> f32 {
    4.0 - if single { -3.5 } else { 0.5 }
}

impl Frame {
    pub fn new(view_proj: Mat4, sky_view_proj: Mat4, camera_pos: glam::Vec3) -> Frame {
        Frame { view_proj, sky_view_proj, camera_pos, fog_color: [0.0; 3], fog_start: 0.0, fog_end: 1.0, fog_max: 0.0, clear_color: [0.02, 0.03, 0.06], color_filter: [0.0; 4], time: 0.0, car_rig: None, car_dent: [[0.0; 16]; DENT_TABLES], overlay_view_proj: None, overlay_rig: None, env_map: None, fb_glow: None, sun: None, sense_of_speed: None, sky_base: 1.0, fov: 65.0, picture: 1.0 }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniform {
    view_proj: [f32; 16],
    sky_view_proj: [f32; 16],
    camera_pos: [f32; 4],
    fog_color: [f32; 4],
    fog: [f32; 4],
    color_filter: [f32; 4],
    time: [f32; 4],
    /// x: the rider reflection scale's field-of-view factor (`rider::fov_factor`), y: 1 when the HUD arrow's rig, with
    /// its full ambient, is the one the props' lit passes find (GU-182).
    view: [f32; 4],
    /// x: 1 / the picture's share of the frame's height (`Frame::picture`), y..w unused.
    picture: [f32; 4],
    /// 0..2 directions, 3..5 colours, 6 ambient, 7.x = 1 when set.
    car_rig: [[f32; 4]; 8],
    /// The cars' 16 zone dent scales, four per vec4, four vec4 per car.
    car_dent: [[f32; 4]; DENT_TABLES * 4],
    /// The objects' own light rigs (`Renderer::set_object_rigs`), `car_rig`'s rows each: an instance with rig index
    /// k > 0 is lit by entry k − 1.
    object_rigs: [[[f32; 4]; 8]; OBJECT_RIGS],
}

/// How many objects' own light rigs a frame holds (the train cars, FUN_00213DD0, R-13; the traffic cars, GU-125).
pub const OBJECT_RIGS: usize = 128;

/// A light rig as the renderer takes it: three directions (light → object), three colours and the ambient.
pub type RigTuple = ([[f32; 3]; 3], [[f32; 3]; 3], [f32; 3]);

/// How many cars' dent tables a frame holds (the player and the opponents' models, by slot).
pub const DENT_TABLES: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuVertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 4],
    uv0: [f32; 2],
    uv1: [f32; 2],
    /// xyz = dent vector − 127.5, w = zone + 1 (0: no morph); set for carpaint vertices only.
    dent: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialParams {
    base_color: [f32; 4],
    tint: [f32; 4],
    scale: [f32; 2],
    kind: u32,
    flags: u32,
    alpha_ref: f32,
    /// Flags bit 14: when non-zero, pass 1's vertex alpha factor C (of 0x80) the GS multiplies the texel alpha by, (At · C) >> 7
    /// (`sprocket`: ftoi0(255 · I · 128) = 127, `envmap::sprocket_alpha`).
    mask_alpha: f32,
    uv_scroll: [f32; 2],
    _pad: [f32; 4],
    /// Rig `texgen` (flags bit 5): mem 53.x, scale, slide, ambient lift (Layer::Rig).
    texgen: [f32; 4],
}

/// A rider material's parameters (flags bit 27; `rider::shade`, scene.wgsl `rider_fold`): base_color = pass 1's mem 42,
/// tint = mem 53, scale = the detail map's UV scale, slide / glow.x = pass 2's mem 42 rgb, glow.y its alpha byte (pass
/// 1's for a single pass), texgen = (texture-matrix scale, mode, fov-scaled, 0).
/// GU-125: a program-15 material's parameters under the traffic begin's basecolor 0x00FFFFFF, i.e. before the first
/// drawn car's body: mem 42 alpha 0 (tint.w, which scene.wgsl takes as the program's alpha × the instance colour's).
/// Under the material's normal blend (Cs − Cd)·0 + Cd and `alphafunc always` with z write the texels then write only
/// depth and frame alpha 0, as on the GS (models.md "Material render states").
fn pre_body_params(params: MaterialParams) -> MaterialParams {
    MaterialParams { tint: [params.tint[0], params.tint[1], params.tint[2], 0.0], ..params }
}

fn rider_params(sh: &rider::RiderShade, flags: u32) -> MaterialParams {
    let byte = if sh.blend == rider::Blend::None { (sh.first[3] * 128.0).round() } else { sh.second_alpha_byte };
    MaterialParams {
        base_color: sh.first,
        tint: sh.mem53,
        scale: sh.detail_scale,
        kind: 0,
        flags,
        alpha_ref: CITY_ALPHA_REF,
        mask_alpha: 0.0,
        uv_scroll: [0.0; 2],
        _pad: [sh.second[0], sh.second[1], sh.second[2], byte],
        texgen: [sh.scale, sh.blend.mode() as f32, sh.fov_scaled as u32 as f32, 0.0],
    }
}

/// The cloaked rider's material (`rider::stealth`, GU-103): textured (bit 0), a rider class (27), one program-9 pass
/// at its texgen (28) whose texture is `__envmap__` (29), under the cloak's mem 53.
const STEALTH_FLAGS: u32 = 1 | 1 << 27 | 1 << 28 | 1 << 29;

/// `distort.shadert`'s draw (VU1 `distort_dc`, vu1.md): Stealth's cloak and the Shield's bubble.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distort {
    /// VU1 mem 51.x (word 0x33): the screen position's push along the normal.
    pub normal_scale: f32,
    /// VU1 mem 53 (word 0x35): the third pass's clip-space scale, then the Fresnel term's min, max and scale.
    pub second: [f32; 4],
    /// Mem 42, the GS base colour DAT_70000080: rgb byte / 255 (0xFF leaves the texel as it is), alpha byte / 128.
    pub color: [f32; 4],
    /// The third pass samples the model's own texture (the Shield's `fx_shield_tex`) instead of `__envmap__`.
    pub own_texture: bool,
    /// Depth written (state 7, `depthwrite`; `distort.shadert` sets none, so the caller's): 1 for the cloak, the
    /// Shield's bubble (0x2F4FA4), Ice's cube (0x2F3188) and the Disruptor's sphere (0x1C7A28).
    pub depth_write: bool,
    /// The 772..775 pass samples the model's own texture at its UVs (Ice's `fx_icecube`), else it adds nothing
    /// (`noalpha` / `fx_no_alpha`).
    pub model_uv_pass: bool,
    /// The light rig of the copy and model-UV passes: one direction and its grey colour, and the ambient (the
    /// cloak's and the Shield's: colours 0, ambient 0.5, so modulate2x leaves the texel).
    pub light_dir: [f32; 3],
    pub light_color: f32,
    pub ambient: f32,
    /// Where its view copy is taken and the model drawn.
    pub site: DistortSite,
}

impl Distort {
    /// The cloak (FUN_002FD818): mem 51 = (−0.045, DAT_00616320), mem 53 = (0.4, 0, 0.2, 1), base colour 0x80FFFFFF.
    pub const CLOAK: Distort = Distort { normal_scale: -0.045, second: [0.4, 0.0, 0.2, 1.0], color: [1.0; 4], own_texture: false, depth_write: true, model_uv_pass: false, light_dir: [0.0, -1.0, 0.0], light_color: 0.0, ambient: 0.5, site: DistortSite::Cloak };
}

/// `distort_dc`'s copy coordinates (vu1.md, GU-103) from the port's clip space: the vertex's clip.xy / w (`ndc`) pushed
/// by mem 51.x along its normal's clip xy (`n`). The PS2's clip matrix carries the ×4 guard band (mem 4..7's x and y
/// × camera +0x198 = 0.25, FUN_0052E1C0), so its (4u, −4v) through the 0.5 / 0.5 texture matrix is 0.5 · the port's
/// u + 0.5: the screen spans the 256 × 256 copy once. scene.wgsl `vs_cloak` does the same.
pub fn distort_copy_st(ndc: [f32; 2], n: [f32; 2], mem51: f32) -> [f32; 2] {
    let (u, v) = (ndc[0] + mem51 * n[0], ndc[1] + mem51 * n[1]);
    [0.5 * u + 0.5, -0.5 * v + 0.5]
}

/// Where a `distort.shadert` model's view copy is taken (abilities.md "Shield's draw", "The Disruptor's overlay").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DistortSite {
    /// The cloaked car body's (FUN_002FD818's copy in its pass-0x100 draw): one copy after the cars' body step, every
    /// cloaked model drawn over it.
    #[default]
    Cloak,
    /// A view draw effect (`Renderer::set_effects`): its own copy of the frame so far, taken where the effect list
    /// puts it, after the pickups (FUN_002F4550 in the Shield's FUN_002F4788 and Ice's FUN_002F2E80 from the holder
    /// draws at 0x511DC0 / 0x511E24; FUN_0052AFB0 in the Disruptor's FUN_001C70E0 at 0x511EC0).
    Effect,
}

/// One draw of the view draw's effect list after the pickups (0x511D68), in its order (`Renderer::set_effects`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// A [`DistortSite::Effect`] model: the frame so far copied into the 256 × 256 texture, then the model.
    Distort(ModelId),
    /// A dynamic layer drawn here instead of with the other layers.
    Layer(DynLayerId),
}

/// One holder's draws FUN_002DBD90 in [`effect_list`]: its shot's bolts (holder +0x78's draw), its effect's models
/// (+0x80 vt+0x30: Ice's cube, the Shield's bubble) and the Shield rings' bolts drawn after its bubble (FUN_002F50B8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HolderEffects {
    pub shot: Option<DynLayerId>,
    pub models: [Option<ModelId>; 2],
    pub rings: Option<DynLayerId>,
}

/// The view draw's effect list (`Renderer::set_effects`): the holders in order (0x511DC0 the session players,
/// 0x511E24 the AI racers), each its shot's bolts, its models and its rings' bolts; then the Disruptor's overlay
/// (0x511EC0): its quads' layer and its sphere.
pub fn effect_list(holders: impl IntoIterator<Item = HolderEffects>, overlay: Option<DynLayerId>, sphere: Option<ModelId>) -> Vec<Effect> {
    let mut out = Vec::new();
    for h in holders {
        out.extend(h.shot.map(Effect::Layer));
        out.extend(h.models.iter().flatten().map(|&m| Effect::Distort(m)));
        out.extend(h.rings.map(Effect::Layer));
    }
    out.extend(overlay.map(Effect::Layer));
    out.extend(sphere.map(Effect::Distort));
    out
}

/// City GS alpha test reference: AREF 0x37 of 0x80 (TEST_1 set by the city draw, FUN_0024ABC0).
pub const CITY_ALPHA_REF: f32 = 55.0 / 128.0;

/// A triangle corner of an AA1 edge draw (GU-126 / GU-127, [`aa1_edge_vertices`]): the vertex and the model-space
/// positions of the triangle's next and previous corners, from which `vs_aa1_edge` finds the triangle's screen edges.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuEdgeVertex {
    vertex: GpuVertex,
    next: [f32; 3],
    prev: [f32; 3],
}

/// The corners of `indices`' triangles for the AA1 edge draw (non-indexed, three per triangle, in index order so a
/// corner's place in its triangle is its vertex index mod 3).
fn aa1_edge_vertices(vertices: &[GpuVertex], indices: &[u32]) -> Vec<GpuEdgeVertex> {
    let mut out = Vec::with_capacity(indices.len() / 3 * 3);
    for tri in indices.chunks_exact(3) {
        let Some(corners) = tri.iter().map(|&i| vertices.get(i as usize).copied()).collect::<Option<Vec<_>>>() else { continue };
        for k in 0..3 {
            out.push(GpuEdgeVertex { vertex: corners[k], next: corners[(k + 1) % 3].position, prev: corners[(k + 2) % 3].position });
        }
    }
    out
}

/// The AA1 edge draw's corners of a primitive (GU-126 / GU-127) and the indices they were built from (rebuilt by
/// [`Renderer::update_vertices`]).
struct EdgeMesh {
    vertices: wgpu::Buffer,
    count: u32,
    indices: Vec<u32>,
}

// Each edge triple follows its own indexed triangle before the next can cover it.
// Non-AA1 draws retain one range for the entire instanced batch.
fn triangle_runs(slots: std::ops::Range<u32>, count: u32, aa1: bool)
    -> impl Iterator<Item = (std::ops::Range<u32>, std::ops::Range<u32>)>
{
    let instances = if aa1 { slots.clone() } else { 0..1 };
    instances.flat_map(move |i| {
        let range = if aa1 { i..i + 1 } else { slots.clone() };
        let n = if aa1 { count / 3 } else { 1 };
        (0..n).map(move |t| (range.clone(), if aa1 { t * 3..t * 3 + 3 } else { 0..count }))
    })
}

struct GpuPrimitive {
    garage_lightmap: bool,
    /// GU-182: `Layer::GarageCar`'s mode, which picks the pipelines.
    garage_car: Option<u8>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    material: usize,
    /// Materials drawn with the GS's AA1 (`mc3_assets::Material::aa1`): the corners of the edge draw.
    edges: Option<EdgeMesh>,
    /// Model-space bounding box (min, max) of the vertices (updated by [`Renderer::update_vertices`]).
    bounds: std::cell::Cell<(Vec3, Vec3)>,
    /// With DLSS, the vertices of `update_vertices` in the last frames (`motion`).
    track: std::cell::RefCell<motion::Track<GpuVertex>>,
}

/// Draw call: one primitive for a run of instances (instances of a mesh are contiguous in the instance buffer).
struct Batch {
    primitive: usize,
    pass: Pass,
    /// Back faces culled (a car material drawn by a sweep: `Material::cull`): the pass's culled pipelines.
    cull: bool,
    /// The car model draw sweep of its material (`Material::sweep`): 0..4 the body (game pass 0x100), 5 / 6 the glass
    /// (pass 0x400).
    sweep: Option<u8>,
    /// Drawn with `colorwrite rgb` (GU-128): the frame alpha is left as it is (`Pipelines::rgb_only`).
    rgb_only: bool,
    /// A folded multi-pass material whose last alpha-writing GS pass is not the alpha its folded blend uses (GU-128,
    /// [`frame_alpha`]): its colour is drawn rgb-only and an alpha-only draw (`Pipelines::frame_alpha`, scene.wgsl
    /// `fs_frame_alpha`) writes the GS's per-pass destination alpha after it.
    frame_alpha: bool,
    /// GU-126 / GU-127: the material draws with PRMODE AA1 (`mc3_assets::Material::aa1`); after its colour, the
    /// coverage edge draw (`Pipelines::aa1_edge`, scene.wgsl `vs_aa1_edge`) blends the triangles' edge pixels.
    aa1: bool,
    instances: std::ops::Range<u32>,
    /// World bounding box of the batch's instances (min, max), for frustum culling (R-06); updated by
    /// `set_instances`.
    bounds: std::cell::Cell<(Vec3, Vec3)>,
}

/// The model-space box (min, max) of `vertices` (min > max when empty).
/// A batch's place in its model's draw order: for a car, the sweep first (FUN_00304278 draws the wheel models, whose
/// materials carry no sweep, before the body sweeps 0..4, each sweep a walk of the whole lodgroup in mesh and
/// material order, FUN_002A7EF8 → FUN_002A98C8), then the primitive; other models in primitive order.
fn draw_order(sweep: Option<u8>) -> u16 {
    sweep.map_or(0, |s| s as u16 + 1)
}

/// Per material of `ordered`'s pass-0x100 batches (`material(b)` = (material, carpaint, tyre)): whether a carpaint
/// batch came after the last tyre batch before the material's first batch (GU-126, `envmap::carbon_mem40`). FUN_002FD818
/// uploads the car's mem 40 before the parts draw, carpaint's setup re-uploads it and the tyre class uploads 3.
fn carpaint_since_tyre(ordered: &[usize], batches: &[Batch], material: impl Fn(usize) -> Option<(usize, bool, bool)>) -> std::collections::HashMap<usize, bool> {
    let mut out = std::collections::HashMap::new();
    let mut car = true;
    for &b in ordered.iter().filter(|&&b| !glass_sweep(batches[b].sweep)) {
        let Some((m, carpaint, tyre)) = material(b) else { continue };
        out.entry(m).or_insert(car);
        if carpaint {
            car = true;
        } else if tyre {
            car = false;
        }
    }
    out
}

/// Which of `ordered`'s batches draw after a carpaint batch of their car's pass-0x100 walk (GU-126): carpaint's draw
/// FUN_003B6DC8 leaves its list's ATST ALWAYS in the state block (`gs::CARS_AFTER_CARPAINT`), and every later
/// material's draw restores what it saved, so the ALWAYS stays until the car ends. The walk starts from the defaults:
/// the car's paint map FUN_002CE830 ends in FUN_002A4EF0 (0x2CEC98) before the parts draw FUN_00304278, so a previous
/// car's leftover never reaches this one, and the wheel models drawn first see the defaults. A tyre's class draw
/// FUN_003BF000 copies the defaults, saves the block and restores that copy, so it would clear a leftover; no wheel
/// part carries carpaint, so the batches before the body's first carpaint keep the defaults' test. The glass sweeps
/// (pass 0x400) start over from FUN_002FD4A8's defaults. Checked in the gu128_onoff `x_off` save's DMA list: TEST
/// 0x5000F at the Jetta's start and its tyres, 0x50003 from its first carpaint to its last part. The game's order is
/// the batch order here (as `rgb_only`, inference: primitive order within a sweep).
fn after_carpaint(ordered: &[usize], batches: &[Batch], carpaint: impl Fn(usize) -> bool) -> Vec<bool> {
    let mut out = vec![false; batches.len()];
    let mut seen = false;
    for &b in ordered.iter().filter(|&&b| !glass_sweep(batches[b].sweep)) {
        out[b] = seen;
        seen |= carpaint(b);
    }
    out
}

/// Which of `ordered`'s batches draw with `colorwrite rgb` (GU-128). A material's draw replays its own states and
/// restores them after (models.md "Who sets what"), so its own `colorwrite` (state 9) applies to it alone; carpaint's
/// draw FUN_003B6DC8 is the exception and leaves its own states behind for the rest of the car's pass 0x100
/// (`gs::CARS_AFTER_CARPAINT`): its colorwrite is rgba (corrected 2026-12-21, GU-126: `gs::CARPAINT_STATES`), the
/// defaults' value, so the batches after it write the frame alpha as before it. The car draw FUN_002FD4A8 copies the
/// defaults (`colorwrite rgba`) in per car and pass, so the glass sweeps (pass 0x400) start over.
fn rgb_only(ordered: &[usize], batches: &[Batch], material: impl Fn(usize) -> Option<(bool, Option<u32>)>) -> Vec<bool> {
    let mut out = vec![false; batches.len()];
    let mut left = 0xF;
    for &b in ordered.iter().filter(|&&b| !glass_sweep(batches[b].sweep)) {
        let (carpaint, own) = material(b).unwrap_or((false, None));
        let cw = own.unwrap_or(left);
        out[b] = cw & 8 == 0 && cw & 7 == 7;
        if carpaint {
            left = cw;
        }
    }
    for &b in ordered.iter().filter(|&&b| glass_sweep(batches[b].sweep)) {
        let cw = material(b).and_then(|m| m.1).unwrap_or(0xF);
        out[b] = cw & 8 == 0 && cw & 7 == 7;
    }
    out
}

/// GU-183: the pass of a prop material with states of its own (the class-2 templates, exported as `extras.mc3.states`
/// with their `alphafunc`, state 4): they replace the prop begin's (FUN_002B3B30), in the same slot and pass.
fn prop_template_pass(pass: Pass, states: &[(u8, u32)]) -> Pass {
    match pass {
        Pass::PropDefault if states.iter().any(|s| s.0 == 4) => Pass::PropTemplate,
        Pass::Prop if states.iter().any(|s| s.0 == 4) => Pass::PropTemplateAlpha,
        p => p,
    }
}

/// Whether a batch of `material` in `pass` takes the alpha-only draw (GU-128, `Batch::frame_alpha`): the folded car
/// passes whose last alpha-writing pass is traced (scene.wgsl `shade`): `car_window` and the emissive lights (one
/// state, `alphafunc always`: pass 2's As), `masked_chrome` (pass 2 `colorwrite rgba`, `alphafunc always`: its As) and
/// `colored_glass` (pass 1 `colorwrite rgb`; pass 2 `rgba`, GEQUAL 63, `failalpha rgbonly`). The first three only
/// under an always-passing test, so the alpha draw needs no test of the colour draw's (`rgb_only`: drawn under a
/// leftover `colorwrite rgb`, the frame alpha stays and there is nothing to draw); `colored_glass`'s own pass 2 mask
/// and test decide its write whatever the first pass's. The masked templates (masked_chrome, the rims'
/// `more_chrome_wheel` and `tex_overlay`, `sprocket`, the brake discs, `car_decal_chrome`) and `default_shiny(_rim)
/// (_no_alpha)` end with a `colorwrite rgba` pass of their own under an always-passing test (`alphafunc always` or
/// GEQUAL AREF 0), so the alpha draw is taken whatever the batch's pass and leftover mask (scene.wgsl: the map's alpha
/// × the program's alpha lane; `bike_brake_rotor` pass 3's As), and so does the tyres' (`colorwrite rgba`, `alphafunc
/// always`: As 0, mem 52.w being 0). The normal rider visor uses the second
/// layer's alpha independently of its combined RGB blend. Carpaint (program 13, `colorwrite rgba`, `alphafunc always`
/// from its list, `gs::CARPAINT_STATES`) when drawn as its three passes (scene.wgsl kind 5): its last pass's As.
fn frame_alpha(material: &mc3_assets::Material, pass: Pass, rgb_only: bool) -> bool {
    use mc3_assets::RigPasses as R;
    if let Layer::CarPaint { paint, vinyl, .. } = &material.layer {
        return (paint.is_some() || vinyl.is_some()) && !rgb_only;
    }
    // GU-182: every `garage_car_*` list decides its own mask and last As.
    if let Layer::GarageCar { .. } = &material.layer {
        return true;
    }
    if let Some(r) = &material.rider {
        // FUN_003C0350, rider_visor_normal.shadert: both layers overwrite A under ALWAYS.
        return r.class == 0x35 && r.blend1 & 0xff == 0x44 && r.blend2.is_some_and(|b| b & 0xff == 0x44);
    }
    let Layer::Rig { extra, .. } = &material.layer else { return false };
    let always = matches!(pass, Pass::TypeBlendAlways | Pass::TypeBlendAlwaysNoZ);
    match extra {
        R::GlassMap | R::Masked { .. } | R::Shiny { .. } | R::Tyre => true,
        R::Window { .. } | R::Emissive => always && !rgb_only,
        _ => false,
    }
}

/// `batches` (in their model's draw order) split by object: `key` gives a buffer slot's (rank, scene instance), None
/// when it is not drawn. By rank, then instance, then batch; rank `u32::MAX` by batch, slots together.
fn object_order(batches: &[(usize, std::ops::Range<u32>)], key: impl Fn(u32) -> Option<(u32, u32)>) -> Vec<(usize, std::ops::Range<u32>)> {
    let mut items: Vec<((u32, u32), usize, u32)> = Vec::new();
    for (at, (_, slots)) in batches.iter().enumerate() {
        items.extend(slots.clone().filter_map(|slot| {
            let (rank, instance) = key(slot)?;
            Some(((rank, if rank == u32::MAX { 0 } else { instance }), at, slot))
        }));
    }
    items.sort_unstable();
    let mut out: Vec<(usize, std::ops::Range<u32>)> = Vec::with_capacity(items.len());
    for ((rank, _), at, slot) in items {
        let batch = batches[at].0;
        match out.last_mut() {
            Some((b, r)) if rank == u32::MAX && *b == batch && r.end == slot => r.end += 1,
            _ => out.push((batch, slot..slot + 1)),
        }
    }
    out
}

// FUN_0022AEC8: latest list insertion first. Stable ties keep the body before
// its loose parts and the parts in their original order, including part-only cars.
fn traffic_order(mut draws: Vec<(u64, ModelId, usize)>) -> Vec<(ModelId, usize)> {
    draws.sort_by_key(|d| std::cmp::Reverse(d.0));
    draws.into_iter().map(|(_, model, copy)| (model, copy)).collect()
}

fn traffic_copies(order: &[usize], nodes: usize, batches: impl Iterator<Item = (usize, std::ops::Range<u32>)>)
    -> Vec<Vec<(usize, std::ops::Range<u32>)>>
{
    if nodes == 0 { return Vec::new(); }
    let mut copies: Vec<Vec<(usize, std::ops::Range<u32>)>> = vec![Vec::new(); order.len().div_ceil(nodes)];
    for (batch, slots) in batches {
        for slot in slots {
            let runs = &mut copies[order[slot as usize] / nodes];
            match runs.last_mut() {
                Some((b, r)) if *b == batch && r.end == slot => r.end += 1,
                _ => runs.push((batch, slot..slot + 1)),
            }
        }
    }
    copies
}

/// The draw order of the pass-0x100 step: each car (indices in draw order) followed by its riders (rider index, owner
/// car) in their order, then the riders whose car is not drawn there (cloaked or hidden: the bike draw's tail still
/// draws its rider, FUN_002FD818 at 0x2FF1BC). `true` marks a rider.
fn rider_order(cars: &[usize], riders: &[(usize, ModelId)]) -> Vec<(usize, bool)> {
    let mut out = Vec::with_capacity(cars.len() + riders.len());
    for &car in cars {
        out.push((car, false));
        out.extend(riders.iter().filter(|r| r.1 .0 == car).map(|r| (r.0, true)));
    }
    out.extend(riders.iter().filter(|r| !cars.contains(&r.1 .0)).map(|r| (r.0, true)));
    out
}

/// The glass sweeps (5, 6) draw in pass 0x400 (FUN_002FD818 → FUN_002FD4A8 → FUN_003033E8), the rest in pass 0x100.
fn glass_sweep(sweep: Option<u8>) -> bool {
    sweep.is_some_and(|s| 5 <= s)
}

fn vertex_bounds(vertices: &[mc3_assets::Vertex]) -> (Vec3, Vec3) {
    vertices.iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |(lo, hi), v| {
        let q = Vec3::from(v.position);
        (lo.min(q), hi.max(q))
    })
}

/// The world box around `local` placed by each of `transforms` (min > max when empty).
fn world_bounds<'a>(local: (Vec3, Vec3), transforms: impl Iterator<Item = &'a Mat4>) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    if local.0.cmpgt(local.1).any() {
        return (lo, hi);
    }
    let (c, e) = ((local.0 + local.1) * 0.5, (local.1 - local.0) * 0.5);
    for t in transforms {
        // Arvo: the box of a transformed box is centre' ± |M3| · extent.
        let wc = t.transform_point3(c);
        let m = glam::Mat3::from_mat4(*t);
        let we = Vec3::new(
            m.row(0).abs().dot(e),
            m.row(1).abs().dot(e),
            m.row(2).abs().dot(e),
        );
        lo = lo.min(wc - we);
        hi = hi.max(wc + we);
    }
    (lo, hi)
}

/// The six clip planes of `view_proj` (wgpu clip space: −w ≤ x, y ≤ w, 0 ≤ z ≤ w), as (n, d) with n · p + d ≥ 0
/// inside.
fn frustum_planes(view_proj: &Mat4) -> [glam::Vec4; 6] {
    let (r0, r1, r2, r3) = (view_proj.row(0), view_proj.row(1), view_proj.row(2), view_proj.row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2]
}

/// False when the box lies wholly outside one of the planes.
fn box_in_frustum(planes: &[glam::Vec4; 6], (lo, hi): (Vec3, Vec3)) -> bool {
    if lo.cmpgt(hi).any() {
        return false;
    }
    planes.iter().all(|p| {
        let n = p.truncate();
        // The box corner farthest along the plane normal.
        let far = Vec3::select(n.cmpge(Vec3::ZERO), hi, lo);
        n.dot(far) + p.w >= 0.0
    })
}

/// A city material's distant variants (GU-111): the game draws a texture's 16 × 16 thumbnail once the object's
/// draw level passes the texture's level count (FUN_002B8718 per texture; FUN_002B6FF0 sets the level per object).
struct ThumbVariants {
    /// Level counts of the base and layer textures; `u32::MAX` when that texture has no thumbnail.
    levels: [u32; 2],
    /// Bind groups with the thumbnail of the base (index 0), the layer (1) or both (2).
    groups: [Option<wgpu::BindGroup>; 3],
}

/// The game's draw level for distance `x` (FUN_002B6508): ⌊log2 x⌋ − 1, plus one when the mantissa is ≥ 1.5, at
/// least 0. `x` is the view distance to the bounding sphere's centre less its radius, clamped at 0.
pub fn draw_level(x: f32) -> u32 {
    if !(x > 0.0) || !x.is_finite() {
        return 0;
    }
    let bits = x.to_bits();
    let exponent = ((bits >> 23) & 0xFF) as i32 - 127;
    let half = (bits & 0x7F_FFFF >= 0x40_0000) as i32;
    (exponent - 1 + half).max(0) as u32
}

/// One car's paint map to draw for a view (FUN_002CE570 and FUN_00303880).
#[derive(Clone, Debug)]
pub struct PaintDraw {
    pub model: ModelId,
    pub textures: mc3_assets::paint::PaintTextures,
    /// `m_additivePaint`.
    pub additive: bool,
    /// FUN_00303880 runs (every paint type but 4).
    pub reflect: bool,
    pub lights: Vec<mc3_assets::paint::PaintLight>,
}

/// paint.wgsl's spot array.
const PAINT_SPOTS: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PaintUniform {
    info: [u32; 4],
    spots: [[[f32; 4]; 2]; PAINT_SPOTS],
}

/// `CityMotion::Frames`: the rate and each frame's bind group and thumbnail variants.
type TextureFrames = (f32, Vec<(wgpu::BindGroup, Option<ThumbVariants>)>);

/// FUN_00597958's frame of `count` at clock `t`.
fn texture_frame(rate: f32, t: f32, count: usize) -> usize {
    ((rate * t) as i32).rem_euclid(count.max(1) as i32) as usize
}

impl GpuModel {
    fn frame_of(&self, material: usize, t: f32) -> Option<&(wgpu::BindGroup, Option<ThumbVariants>)> {
        let (rate, frames) = self.texture_frames.get(&material)?;
        frames.get(texture_frame(*rate, t, frames.len()))
    }

    fn group(&self, material: usize, t: f32) -> &wgpu::BindGroup {
        self.frame_of(material, t).map_or(&self.material_groups[material], |f| &f.0)
    }

    fn thumb(&self, material: usize, t: f32) -> Option<&ThumbVariants> {
        self.frame_of(material, t).map_or_else(|| self.thumbs.get(material)?.as_ref(), |f| f.1.as_ref())
    }
}

struct GpuModel {
    /// With DLSS, the instances' matrices in the last frames, by slot (`motion`).
    track: std::cell::RefCell<motion::Track<Mat4>>,
    material_groups: Vec<wgpu::BindGroup>,
    texture_frames: std::collections::HashMap<usize, TextureFrames>,
    window_params: Vec<(wgpu::Buffer, [f32; 4])>,
    decal_params: Vec<(wgpu::Buffer, MaterialParams)>,
    /// The light lenses (`Material::light`, `set_car_lights`).
    light_params: Vec<(mc3_assets::LightLens, wgpu::Buffer, [f32; 4])>,
    wheel_params: Vec<(WheelPart, wgpu::Buffer, MaterialParams)>,
    /// The brake discs' materials (`set_brake_temp`).
    brake_params: Vec<(mc3_assets::BrakeShader, wgpu::Buffer, MaterialParams)>,
    /// The carbon fibre and emissive-light materials (both draw by the last mem 40 upload) and whether a carpaint
    /// material drew after the last tyre before them (`carpaint_since_tyre`, `set_car_mem40`).
    carbon_params: Vec<(wgpu::Buffer, bool)>,
    /// Per material: its thumbnail variants (PS2 look only), or None.
    thumbs: Vec<Option<ThumbVariants>>,
    /// Per `Material::pre_body` material: its bind groups at mem 42 alpha 0 (GU-125), by thumbnail state (none, base,
    /// layer, both; the thumbnail ones when it has them), for the `pre_body_slots` instances.
    pre_body_groups: Vec<Option<[Option<wgpu::BindGroup>; 4]>>,
    /// Per buffer slot: whether the instance draws its `pre_body` materials at mem 42 alpha 0 (`set_pre_body`; the
    /// traffic's first drawn car), or None for none.
    pre_body_slots: Option<Vec<bool>>,
    /// Slot 5 only. Each copy owns its primitive-ordered runs in the shared GPU buffers.
    traffic_copies: Vec<Vec<(usize, std::ops::Range<u32>)>>,
    /// Per buffer slot: the instance's draw bounding sphere (world centre, radius), when exported.
    spheres: Vec<Option<glam::Vec4>>,
    /// The thumbnails' textures, kept alive with the model.
    _thumb_textures: Vec<wgpu::Texture>,
    /// The scene's textures (indexed like `Scene::textures`), for [`Renderer::update_texture`].
    textures: Vec<wgpu::Texture>,
    primitives: Vec<GpuPrimitive>,
    /// Per scene mesh: its range in `primitives`.
    mesh_primitives: Vec<std::ops::Range<usize>>,
    instance_buffer: wgpu::Buffer,
    /// Buffer slot -> scene instance index (instances are sorted by mesh for batching).
    order: Vec<usize>,
    batches: Vec<Batch>,
    /// The batches in model order (primitive = mesh then material, then first instance), the draw order within a
    /// step's pass group.
    ordered: Vec<usize>,
    visible: bool,
    /// A car: its instances take the frame's dent table of this slot.
    dent: Option<u8>,
    /// Drawn in the overlay pass with `Frame::overlay_view_proj`, not with the scene.
    overlay: bool,
    /// `distort.shadert` (Stealth's cloak, car +0x281; the Shield's bubble): every batch is drawn through
    /// `Pipelines::cloak` over a copy of the view with these parameters.
    cloak: Option<Distort>,
    /// A cloaked bike's rider or its head (`Renderer::set_rider_stealth`): every batch drawn once through
    /// `rider_stealth.shadert` (`Renderer::stealth_group`) in its place in the pass-0x100 step.
    stealth: bool,
    /// Drawn in the game's pass 0x20 at this renderer slot (the traffic 5, the trains 6), after the city's additive
    /// and decal slots, instead of with the other non-city models.
    pass_0x20: Option<u8>,
    /// Per buffer slot of a pass-0x20 model: drawn in pass 0x10 instead, before every body (the traffic's drop-shadow
    /// nodes, FUN_0022AEC8); empty = none.
    pass_0x10: Vec<bool>,
    /// A car (its materials carry draw sweeps): drawn by the car renderer (slot 10) in the game's passes 0x100 (the
    /// body sweeps 0..4, FUN_00304278) and 0x400 (the glass sweeps 5 / 6, FUN_003033E8), after the city's blend slot.
    car: bool,
    /// Where the model draws when the city's passes do not place it (`Renderer::set_site`, GU-125).
    site: Site,
    /// Per view (the index in `render_views`): which buffer slots are drawn (R-06: the city's visibility lists); None
    /// or a missing view = every slot.
    masks: Vec<Option<Vec<bool>>>,
    /// Per view, the drawn (batch, buffer slots) in the game's object order (`set_view_order`); None = batch order.
    orders: Vec<Option<Vec<(usize, std::ops::Range<u32>)>>>,
    /// Per buffer slot, each view's prop fade (`set_view_fades`); empty = 1 everywhere.
    fades: Vec<[f32; FADE_VIEWS]>,
    /// Which buffer slots the car environment map draws (`set_env_mask`); None = nothing.
    env_mask: Option<Vec<bool>>,
}

/// An uploaded scene not yet in a renderer (`Renderer::add_built`).
pub struct BuiltModel(GpuModel);

/// Uploads scenes without the renderer (`Renderer::model_builder`).
pub struct ModelBuilder {
    device: wgpu::Device,
    queue: wgpu::Queue,
    material_layout: wgpu::BindGroupLayout,
    /// The clamping sampler of the 256 × 256 render textures (`__envmap__`, `__metalflake__`).
    clamp_sampler: wgpu::Sampler,
    sampler: wgpu::Sampler,
    white: wgpu::TextureView,
    ps2_mips: bool,
}

impl ModelBuilder {
    pub fn build(&self, scene: &Scene) -> BuiltModel {
        let (device, queue) = (&self.device, &self.queue);
        let (textures, views): (Vec<wgpu::Texture>, Vec<wgpu::TextureView>) =
            scene.textures.iter().map(|t| if t.target { target_texture(device, queue, t) } else { texture_with_levels(device, queue, t.width, t.height, &t.rgba, if self.ps2_mips { &t.mips } else { &[] }) }).unzip();

        // City thumbnails (GU-111): with the PS2 look, like the game's own mip levels.
        let mut thumb_textures = Vec::new();
        let thumb_views: Vec<Option<wgpu::TextureView>> = scene
            .textures
            .iter()
            .map(|t| {
                let th = t.thumb.as_ref().filter(|_| self.ps2_mips)?;
                let (tex, _) = texture_with_levels(device, queue, 16, 16, th, &[]);
                let view = tex.create_view(&wgpu::TextureViewDescriptor { mip_level_count: Some(1), ..Default::default() });
                thumb_textures.push(tex);
                Some(view)
            })
            .collect();
        let mut window_params = Vec::new();
        let mut light_params = Vec::new();
        let mut decal_params = Vec::new();
        let mut wheel_params = Vec::new();
        let mut brake_params = Vec::new();
        let mut carbon_buffers = Vec::new();
        let mut thumbs = Vec::new();
        let mut texture_frames = std::collections::HashMap::new();
        let mut pre_body_groups = Vec::new();
        let material_groups = scene
            .materials
            .iter()
            .enumerate()
            .map(|(mi, m)| {
                let wheel = if m.rim { Some(WheelPart::Rim) }
                    else if m.rim_insert { Some(WheelPart::Insert) }
                    else if m.brake == Some(mc3_assets::BrakeShader::Caliper) { Some(WheelPart::Caliper) }
                    else { m.body_chrome().map(|exhaust| if exhaust { WheelPart::Exhaust } else { WheelPart::Chrome }) };
                let (kind, layer, tint, scale) = match m.layer {
                    Layer::None => (0, None, [1.0; 4], [1.0; 2]),
                    Layer::Window { texture, tint } => (1, Some(texture), tint, [1.0; 2]),
                    Layer::GarageLightmap { texture, floor } => (6, Some(texture), [1.0, 1.0, 1.0, if floor { 1.0 } else { 0.0 }], [1.0; 2]),
                    Layer::GarageCar { texture, mode, lit } => (7, Some(texture), [mode as f32, lit as u32 as f32, 0.0, 1.0], [1.0; 2]),
                    Layer::Detail { texture, scale } => (2, Some(texture), [1.0; 4], scale),
                    Layer::Water => (3, None, [1.0; 4], [1.0; 2]),
                    Layer::Specular { texture, tint } => (4, Some(texture), tint, [1.0; 2]),
                    Layer::Rig { scale, extra: mc3_assets::RigPasses::Caliper { dot }, .. } => (0, Some(dot), scale, [1.0; 2]),
                    Layer::Rig { scale, extra: mc3_assets::RigPasses::Shiny { texture: Some(t), .. }, .. } => (0, Some(t), scale, [1.0; 2]),
                    Layer::Rig { scale, .. } => (0, None, scale, [1.0; 2]),
                    Layer::BaseColor => (0, None, [1.0; 4], [1.0; 2]),
                    Layer::CarPaint { paint: None, vinyl: None, .. } => (0, None, [1.0; 4], [1.0; 2]),
                    Layer::CarPaint { vinyl, params, .. } => (5, vinyl, params, [1.0; 2]),
                };
                // Car paint: bit 1 the paint map replaces the base texture, bit 2 a vinyl is bound.
                let (base, paint_flags) = match m.layer {
                    Layer::CarPaint { paint, vinyl, .. } => (paint.or(m.base), (paint.is_some() as u32) << 1 | (vinyl.is_some() as u32) << 2),
                    // Bit 3: lit by the car rig; bit 5: the base texture through `texgen reflect`.
                    // Bit 6: the instance colour multiplies the rig's sum and gives the alpha (`tinted`).
                    // Bits 10 / 11: the texgen samples the environment map / its specular copy (the chrome classes,
                    // R-11), when the view drew it.
                    // Bit 12: `car_window`'s second pass, the map over the glass (texgen = its mem 53 parameters).
                    // Bit 13: carbon fibre's passes 2 and 3 (texgen.xy = pass 1's mem 52 UV scale and offset).
                    // Bit 14: masked_chrome's pass 2, the map by the texture's alpha (texgen = its class setup's).
                    // Bit 15: VU program 1's lit branch, the rig × the vertex colour / 255 (`RigPasses::VertexColour`).
                    // Bit 16: masked_chrome's pass 2 runs program 7, whose texgen colour is (1, 1, 1, F) × mem 42 (no
                    // rig); the rims' `more_chrome_wheel` (`rim`) runs program 17 and `sprocket` (`lit`) program 6, both
                    // rig-lit. Bit 17: that pass (or `Shiny`'s) lays `__specular__` instead of `__envmap__`. Bit 18: the
                    // rims' `tex_overlay`, the base texture over the chrome. Bits 19 / 20: `default_shiny_rim` /
                    // `_no_alpha`'s pass 2 (program 11's texgen; texgen = (mem 53.x, scale, slide, 0)).
                    Layer::Rig { texgen, tinted, opaque, extra, .. } => (
                        m.base,
                        // Bit 1 (with bit 19): `Shiny`'s pass 2 lays the layer texture, not the map.
                        8 | (matches!(extra, mc3_assets::RigPasses::Shiny { texture: Some(_), .. }) as u32) << 1
                            | (texgen.is_some() as u32) << 5
                            | (tinted as u32) << 6
                            | (opaque as u32) << 7
                            | ((texgen.is_some() && m.slot.as_deref() == Some("__envmap__")) as u32) << 10
                            | ((texgen.is_some() && m.slot.as_deref() == Some("__specular__")) as u32) << 11
                            | (matches!(extra, mc3_assets::RigPasses::Window { .. }) as u32) << 12
                            | (matches!(extra, mc3_assets::RigPasses::Carbon { .. }) as u32) << 13
                            | (matches!(extra, mc3_assets::RigPasses::Masked { .. }) as u32) << 14
                            | (matches!(extra, mc3_assets::RigPasses::VertexColour | mc3_assets::RigPasses::Caliper { .. }) as u32) << 15
                            | ((matches!(extra, mc3_assets::RigPasses::Masked { lit: false, .. }) && !m.rim) as u32) << 16
                            | (matches!(extra, mc3_assets::RigPasses::Masked { specular: true, .. } | mc3_assets::RigPasses::Shiny { specular: true, .. } | mc3_assets::RigPasses::Rubber { specular: true }) as u32) << 17
                            | (matches!(extra, mc3_assets::RigPasses::Masked { overlay: true, .. }) as u32) << 18
                            | (matches!(extra, mc3_assets::RigPasses::Shiny { .. }) as u32) << 19
                            | (matches!(extra, mc3_assets::RigPasses::Shiny { no_alpha: true, .. }) as u32) << 20
                            // Bit 21: `brake_caliper`'s pass 2, the layer texture added by the first's alpha. Bit 22:
                            // `bike_brake_rotor`'s heat: the chrome's and pass 3's alpha × _pad[2].
                            | (matches!(extra, mc3_assets::RigPasses::Caliper { .. }) as u32) << 21
                            | ((m.brake == Some(mc3_assets::BrakeShader::BikeRotor)) as u32) << 22
                            // Bit 23: `carpaint_novinyl`'s pass 2, the map over the paint by a Fresnel alpha.
                            | (matches!(extra, mc3_assets::RigPasses::PaintFresnel) as u32) << 23
                            // Bit 24: `rubber`'s pass 2, the map (bit 17: `__specular__`) by a Fresnel alpha.
                            | (matches!(extra, mc3_assets::RigPasses::Rubber { .. }) as u32) << 24
                            // Bit 25: the emissive lights' program 10 pass 2, the map by a Fresnel alpha.
                            | (matches!(extra, mc3_assets::RigPasses::Emissive) as u32) << 25
                            // Bit 26: `colored_glass`'s pass 2, the map by a Fresnel alpha.
                            | (matches!(extra, mc3_assets::RigPasses::GlassMap) as u32) << 26
                            // Bit 30 (without the riders' 27): the tyres' pass 2, `__specular__` by the texel alpha.
                            | (matches!(extra, mc3_assets::RigPasses::Tyre) as u32) << 30,
                    ),
                    _ => (m.base, 0),
                };
                // Bit 4: the pass's texture matrix (scale, uv_scroll the speeds, _pad[0..2] the offsets).
                // Bit 8: the instance colour is the base colour (`ambient_body`); bit 9: a material of a model that has
                // such materials, which ignores the instance colour.
                let base_colored = scene.materials.iter().any(|x| x.layer == Layer::BaseColor);
                let instance_flags = match m.layer {
                    Layer::BaseColor => 1 << 8,
                    _ if base_colored => 1 << 9,
                    _ => 0,
                };
                // Bit 2 (kind 0, without bit 3): a `.type` pass of VU program 15 (`Material::vu15`, GU-125), which reads
                // no vertex colour; tint = its mem 42 before the instance colour.
                let vu15 = m.vu15.filter(|_| kind == 0 && matches!(m.layer, Layer::None | Layer::BaseColor));
                let tint = vu15.unwrap_or(tint);
                let flags = base.is_some() as u32 | paint_flags | (m.tex_matrix.is_some() as u32) << 4 | instance_flags | (vu15.is_some() as u32) << 2
                    // Bit 31 outside the rider layout: ped.shadert's opaque overwrite has basecolor alpha zero.
                    | (u32::from(m.name == "ped.shadert") << 31);
                let (scale, uv_scroll, pad) = match m.tex_matrix {
                    Some([su, sv, fu, fv, ou, ov]) => ([su, sv], [fu, fv], [ou, ov, 0.0, 0.0]),
                    None => (scale, m.uv_scroll, [0.0; 4]),
                };
                let mut params = MaterialParams { base_color: m.base_color, tint, scale, kind, flags, alpha_ref: CITY_ALPHA_REF, mask_alpha: 0.0, uv_scroll, _pad: pad, texgen: match m.layer {
                    Layer::Rig { texgen: Some(t), .. } => t,
                    Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Window { params }, .. } => params,
                    Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Carbon { uv }, .. } => [uv[0], uv[1], 3.0, 0.0],
                    // The emissive lights: texgen.z the mem 40.x they draw with (3 until `set_car_mem40`).
                    Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Emissive, .. } => [0.0, 0.0, 3.0, 0.0],
                    Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Masked { texgen, .. }, .. } => texgen,
                    Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Shiny { .. }, .. } => crate::envmap::SHINY_TEXGEN,
                    Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Caliper { .. }, .. } => [0.8, 3.0, 0.5, 0.0],
                    Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Rubber { .. }, .. } => crate::envmap::RUBBER_TEXGEN,
                    Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Tyre, .. } => crate::envmap::TYRE_TEXGEN,
                    _ => [0.0; 4],
                } };
                // The cards' mark for the vertex stage (scene.wgsl `card_model`).
                if m.city == Some(mc3_assets::CityMotion::Card) {
                    params._pad[3] = -1.0;
                }
                // GU-127: `sprocket`'s pass 1 (program 1's lit branch, `colorwrite a`) writes the texel alpha × ftoi0(the
                // +128 byte · I · 128) >> 7; every sprocket vertex of the 14 bikes holds 255, so C = 127.
                if m.template() == "sprocket" && matches!(m.layer, Layer::Rig { extra: mc3_assets::RigPasses::Masked { lit: true, .. }, .. }) {
                    params.mask_alpha = envmap::sprocket_alpha_byte(255);
                }
                // GU-173: a class that rescales its reflection layer each frame (FUN_003B5F50) gets −lod as the texgen
                // scale; scene.wgsl `texgen_scale` makes it lod × the view's field-of-view factor.
                let scaled_layer = matches!(m.layer, Layer::Rig { texgen: Some(_), .. }
                    | Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Masked { .. } | mc3_assets::RigPasses::Shiny { .. } | mc3_assets::RigPasses::Rubber { .. } | mc3_assets::RigPasses::Tyre, .. });
                if let (true, Some(lod)) = (scaled_layer, m.fov_lod()) {
                    if params.texgen[1] > 0.0 {
                        params.texgen[1] = -lod;
                    }
                }
                // The rider classes' two passes folded into one fragment (flags bit 27; `rider::shade`, scene.wgsl):
                // base_color = pass 1's mem 42, tint = mem 53, scale = the detail map's UV scale, slide / glow.x =
                // pass 2's mem 42 rgb, glow.y its alpha byte (pass 1's for a single pass), texgen = (texture-matrix
                // scale, mode, fov-scaled, 0). Bit 28: the base texture at program 9's texgen (a single pass); bit 29:
                // that base is `__envmap__`; bits 30 / 31: pass 2's texture is `__envmap__` / `__specular__`.
                let (params, layer) = match &m.rider {
                    Some(r) => {
                        let sh = rider::shade(r, r.modulate2x);
                        let single = sh.blend == rider::Blend::None;
                        let flags = base.is_some() as u32
                            | 1 << 27
                            | (single as u32) << 28
                            | (single && m.slot.as_deref() == Some("__envmap__")) as u32 * (1 << 29)
                            | (!single && r.second_slot.as_deref() == Some("__envmap__")) as u32 * (1 << 30)
                            | (!single && r.second_slot.as_deref() == Some("__specular__")) as u32 * (1 << 31);
                        (rider_params(&sh, flags), if single { None } else { r.second })
                    }
                    None => (params, layer),
                };
                let window = matches!(m.layer, Layer::Rig { extra: mc3_assets::RigPasses::Window { .. }, .. });
                // The materials that draw by the car's mem 40.x (texgen.z, `set_car_mem40`): carbon fibre (program 12)
                // and the emissive lights (program 10), whose classes upload none (GU-126).
                let carbon = matches!(m.layer, Layer::Rig { extra: mc3_assets::RigPasses::Carbon { .. }, .. }
                    | Layer::Rig { texgen: None, extra: mc3_assets::RigPasses::Emissive, .. });
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("material params"),
                    contents: bytemuck::bytes_of(&params),
                    usage: if window || carbon || m.light.is_some() || wheel.is_some() || m.brake.is_some() || m.is_decal() { wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST } else { wgpu::BufferUsages::UNIFORM },
                });
                if carbon { carbon_buffers.push((mi, buffer.clone())); }
                if window { window_params.push((buffer.clone(), tint)); }
                if let Some(light) = m.light { light_params.push((light, buffer.clone(), params.tint)); }
                if let Some(part) = wheel { wheel_params.push((part, buffer.clone(), params)); }
                if let Some(b) = m.brake.filter(|b| *b != mc3_assets::BrakeShader::Caliper) { brake_params.push((b, buffer.clone(), params)); }
                if m.is_decal() { decal_params.push((buffer.clone(), params)); }
                let base_view = base.and_then(|i| views.get(i)).unwrap_or(&self.white);
                let layer_view = layer.and_then(|i| views.get(i)).unwrap_or(&self.white);
                // aa_trim / carpaint_novinyl draw the paint map alone through the base sampler (carpaint clamps in the shader).
                let sampler = if matches!(m.layer, Layer::Rig { texgen: Some(_), .. }) && m.slot.as_deref() == Some("__metalflake__") { &self.clamp_sampler } else { &self.sampler };
                let group_of = |buffer: &wgpu::Buffer, base_view: &wgpu::TextureView, layer_view: &wgpu::TextureView| {
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &self.material_layout,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(base_view) },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(layer_view) },
                            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(sampler) },
                        ],
                    })
                };
                let group = |base_view: &wgpu::TextureView, layer_view: &wgpu::TextureView| group_of(&buffer, base_view, layer_view);
                let thumb_of = |t: Option<usize>| t.and_then(|i| Some((thumb_views.get(i)?.as_ref()?, scene.textures[i].level_count as u32)));
                let (base_thumb, layer_thumb) = (thumb_of(base), thumb_of(layer));
                let variants = |base_view: &wgpu::TextureView, base_thumb: Option<(&wgpu::TextureView, u32)>| {
                    (base_thumb.is_some() || layer_thumb.is_some()).then(|| ThumbVariants {
                        levels: [base_thumb.map_or(u32::MAX, |t| t.1), layer_thumb.map_or(u32::MAX, |t| t.1)],
                        groups: [
                            base_thumb.map(|(b, _)| group(b, layer_view)),
                            layer_thumb.map(|(l, _)| group(base_view, l)),
                            base_thumb.zip(layer_thumb).map(|((b, _), (l, _))| group(b, l)),
                        ],
                    })
                };
                thumbs.push(variants(base_view, base_thumb));
                if let Some(mc3_assets::CityMotion::Frames { rate, textures }) = &m.city {
                    let frames = textures.iter().map(|&t| {
                        let view = views.get(t).unwrap_or(&self.white);
                        (group(view, layer_view), variants(view, thumb_of(Some(t))))
                    });
                    texture_frames.insert(mi, (*rate, frames.collect()));
                }
                // GU-125: the pre-body block of the first car the traffic draw draws sees the begin's basecolor
                // 0x00FFFFFF: mem 42 alpha 0 (scene.wgsl's program-15 alpha = tint.w × the instance's).
                pre_body_groups.push(m.pre_body.then(|| {
                    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("material params (pre-body window)"),
                        contents: bytemuck::bytes_of(&pre_body_params(params)),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                    [
                        Some(group_of(&buffer, base_view, layer_view)),
                        base_thumb.map(|(b, _)| group_of(&buffer, b, layer_view)),
                        layer_thumb.map(|(l, _)| group_of(&buffer, base_view, l)),
                        base_thumb.zip(layer_thumb).map(|((b, _), (l, _))| group_of(&buffer, b, l)),
                    ]
                }));
                group(base_view, layer_view)
            })
            .collect();

        let mut primitives = Vec::new();
        let mut mesh_primitives = Vec::new();
        for mesh in &scene.meshes {
            let start = primitives.len();
            for p in &mesh.primitives {
                // The morph stage runs in programs 13 (carpaint) and 10 (`specular2_dc`); program 15 reads +128 as
                // skin weights.
                let morph = matches!(scene.materials.get(p.material).map(|m| &m.layer), Some(Layer::CarPaint { .. } | Layer::Rig { morph: true, .. }));
                // VU program 1's lit branch reads the +128 alpha byte too (vu1.md "Program 1"): a packed car mesh
                // exports it as `_DENT`.w (the raw fourth byte + 1), COLOR_0.a being forced to 0x80.
                let cpv = matches!(scene.materials.get(p.material).map(|m| &m.layer), Some(Layer::Rig { extra: mc3_assets::RigPasses::VertexColour, .. }));
                let vertices: Vec<GpuVertex> = p
                    .vertices
                    .iter()
                    .map(|v| GpuVertex {
                        position: v.position,
                        normal: v.normal,
                        color: if cpv && 0.5 < v.dent[3] { [v.color[0], v.color[1], v.color[2], (v.dent[3] - 1.0) / 128.0] } else { v.color },
                        uv0: v.uv0,
                        uv1: v.uv1,
                        dent: if morph && 0.5 < v.dent[3] { [v.dent[0] - 127.5, v.dent[1] - 127.5, v.dent[2] - 127.5, v.dent[3]] } else { [0.0; 4] },
                    })
                    .collect();
                let aa1 = scene.materials.get(p.material).is_some_and(|m| m.aa1());
                let edges = aa1.then(|| {
                    let corners = aa1_edge_vertices(&vertices, &p.indices);
                    EdgeMesh {
                        vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("aa1 edge corners"),
                            contents: if corners.is_empty() { &[0u8; std::mem::size_of::<GpuEdgeVertex>()] } else { bytemuck::cast_slice(&corners) },
                            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        }),
                        count: corners.len() as u32,
                        indices: p.indices.clone(),
                    }
                });
                primitives.push(GpuPrimitive {
                    garage_lightmap: matches!(scene.materials.get(p.material).map(|m| &m.layer), Some(Layer::GarageLightmap { .. })),
                    garage_car: scene.materials.get(p.material).and_then(|m| match m.layer {
                        Layer::GarageCar { mode, .. } => Some(mode),
                        _ => None,
                    }),
                    edges,
                    vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("mesh vertices"),
                        contents: bytemuck::cast_slice(&vertices),
                        // COPY_DST: skinned characters rewrite their vertices each frame (`update_vertices`).
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    }),
                    indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("mesh indices"),
                        contents: bytemuck::cast_slice(&p.indices),
                        usage: wgpu::BufferUsages::INDEX,
                    }),
                    index_count: p.indices.len() as u32,
                    material: p.material,
                    bounds: std::cell::Cell::new(vertex_bounds(&p.vertices)),
                    track: Default::default(),
                });
            }
            mesh_primitives.push(start..primitives.len());
        }
        // Instances sorted by (pass, mesh): each run of one mesh in one pass is a batch.
        let mut order: Vec<usize> = (0..scene.instances.len()).collect();
        order.sort_by_key(|&i| (scene.instances[i].pass, scene.instances[i].mesh));
        let mut batches = Vec::new();
        // Per batch: its pass came from its material's states (a `Pass::Default` instance), for `after_carpaint`.
        let mut from_states = Vec::new();
        let mut i = 0;
        while i < order.len() {
            let (mesh, pass) = (scene.instances[order[i]].mesh, scene.instances[order[i]].pass);
            let mut j = i;
            while j < order.len() && scene.instances[order[j]].mesh == mesh && scene.instances[order[j]].pass == pass {
                j += 1;
            }
            for primitive in mesh_primitives[mesh].clone() {
                let bounds = world_bounds(primitives[primitive].bounds.get(), order[i..j].iter().map(|&k| &scene.instances[k].transform));
                // `ambient_body` (Layer::BaseColor) in an opaque node blends by its base colour's alpha (GU-115).
                let pass = match pass {
                    Pass::Opaque if scene.materials.get(primitives[primitive].material).is_some_and(|m| m.layer == Layer::BaseColor) => Pass::BaseColor,
                    // R-08: a material whose render states resolved to a pass (cars, `Scene::resolve_material_states`).
                    Pass::Default => scene.materials.get(primitives[primitive].material).and_then(|m| m.pass).unwrap_or(Pass::Default),
                    p => prop_template_pass(p, scene.materials.get(primitives[primitive].material).map_or(&[], |m| &m.states)),
                };
                let material = scene.materials.get(primitives[primitive].material);
                let (cull, sweep) = material.map_or((false, None), |m| (m.cull, m.sweep));
                let aa1 = material.is_some_and(|m| m.aa1()) && primitives[primitive].edges.is_some();
                from_states.push(scene.instances[order[i]].pass == Pass::Default && material.is_some_and(|m| !m.states.is_empty()));
                batches.push(Batch { primitive, pass, cull, sweep, rgb_only: false, frame_alpha: false, aa1, instances: i as u32..j as u32, bounds: std::cell::Cell::new(bounds) });
            }
            i = j;
        }
        let car = scene.materials.iter().any(|m| m.sweep.is_some());
        let mut ordered: Vec<usize> = (0..batches.len()).collect();
        ordered.sort_by_key(|&b| (draw_order(batches[b].sweep), batches[b].primitive, batches[b].instances.start));
        if car {
            let after = after_carpaint(&ordered, &batches, |b| scene.materials.get(primitives[batches[b].primitive].material).is_some_and(|m| matches!(m.layer, Layer::CarPaint { .. })));
            for (b, batch) in batches.iter_mut().enumerate() {
                if after[b] && from_states[b] {
                    batch.pass = scene.materials.get(primitives[batch.primitive].material).and_then(|m| m.pass_after_carpaint).unwrap_or(Pass::Default);
                }
            }
        }
        let rgb = rgb_only(&ordered, &batches, |b| {
            let m = scene.materials.get(primitives[batches[b].primitive].material)?;
            Some((matches!(m.layer, Layer::CarPaint { .. }), m.states.iter().rev().find(|s| s.0 == 9).map(|s| s.1)))
        });
        let since = carpaint_since_tyre(&ordered, &batches, |b| {
            let m = scene.materials.get(primitives[batches[b].primitive].material)?;
            Some((primitives[batches[b].primitive].material, matches!(m.layer, Layer::CarPaint { .. }), matches!(m.layer, Layer::Rig { extra: mc3_assets::RigPasses::Tyre, .. })))
        });
        let carbon_params: Vec<(wgpu::Buffer, bool)> = carbon_buffers.into_iter().map(|(mi, b)| (b, since.get(&mi).copied().unwrap_or(true))).collect();
        for (batch, rgb) in batches.iter_mut().zip(rgb) {
            batch.rgb_only = rgb;
            if let Some(m) = scene.materials.get(primitives[batch.primitive].material) {
                batch.frame_alpha = frame_alpha(m, batch.pass, rgb);
                batch.rgb_only |= batch.frame_alpha;
            }
        }
        let matrices: Vec<[f32; 26]> = order.iter().map(|&i| instance_data(&scene.instances[i].transform, [1.0; 4], None, 0, [1.0; FADE_VIEWS])).collect();
        let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("instances"),
            contents: if matrices.is_empty() { &[0u8; INSTANCE_STRIDE as usize] } else { bytemuck::cast_slice(&matrices) },
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let spheres = order.iter().map(|&i| scene.instances[i].sphere.map(glam::Vec4::from)).collect();
        BuiltModel(GpuModel {
            track: Default::default(),
            material_groups,
            texture_frames,
            thumbs,
            pre_body_groups,
            pre_body_slots: None, traffic_copies: Vec::new(),
            window_params,
            light_params,
            decal_params,
            wheel_params,
            brake_params,
            carbon_params,
            spheres,
            _thumb_textures: thumb_textures,
            textures,
            primitives,
            mesh_primitives,
            instance_buffer,
            order,
            ordered,
            batches,
            visible: true,
            dent: None,
            overlay: false,
            cloak: None,
            stealth: false,
            pass_0x20: None,
            pass_0x10: Vec::new(),
            car,
            site: Site::Main,
            masks: Vec::new(),
            orders: Vec::new(),
            fades: Vec::new(),
            env_mask: None,
        })
    }
}

impl Renderer {
    pub fn set_decal_color(&self, queue: &wgpu::Queue, id: ModelId, color: Option<mc3_assets::vinyl::DecalColor>) {
        let Some(model) = self.models.get(id.0) else { return };
        for (buffer, installed) in &model.decal_params {
            let mut params = *installed;
            if let Some(color) = color {
                params.tint = color.scale();
                params.flags = (params.flags & !(1 << 14)) | ((color.chrome as u32) << 14);
                params.texgen = [0.8, 0.5, 0.5, color.rgba[3]];
            }
            queue.write_buffer(buffer, 0, bytemuck::bytes_of(&params));
        }
    }

    /// Restore the loaded material for every part outside the current preview.
    pub fn preview_wheel(&self, queue: &wgpu::Queue, id: ModelId, preview: Option<(WheelPart, [f32; 4])>) {
        let Some(model) = self.models.get(id.0) else { return };
        for (part, buffer, installed) in &model.wheel_params {
            let mut params = *installed;
            if let Some((_, c)) = preview.filter(|(target, _)| target == part) {
                match part {
                    WheelPart::Caliper => params.tint = mc3_assets::insert_scale(c),
                    WheelPart::Rim => {
                        params.tint = mc3_assets::wheel_scale(c, params.tint[3]);
                        params.texgen[3] = c[3];
                    }
                    WheelPart::Insert => params.tint = mc3_assets::insert_scale(c),
                    // As `Material::set_body_chrome`; flag bit 14 is `masked_chrome`.
                    WheelPart::Chrome | WheelPart::Exhaust => {
                        let masked = params.flags & (1 << 14) != 0;
                        params.tint = mc3_assets::wheel_scale(c, params.tint[3]);
                        if masked {
                            for x in &mut params.tint[..3] { *x *= 128.0 / 255.0; }
                        }
                        if masked || params.flags & (1 << 5) != 0 { params.texgen[3] = c[3]; }
                    }
                }
            }
            queue.write_buffer(buffer, 0, bytemuck::bytes_of(&params));
        }
    }

    /// The car's mem 40.x this frame (`envmap::car_mem40`): its carbon fibre and emissive-light materials draw with it,
    /// or with the tyre class's 3 when no carpaint drew after the last tyre (`envmap::carbon_mem40`).
    pub fn set_car_mem40(&self, queue: &wgpu::Queue, id: ModelId, x: u32) {
        let Some(model) = self.models.get(id.0) else { return };
        for (buffer, since) in &model.carbon_params {
            let v = envmap::carbon_mem40(x, *since) as f32;
            queue.write_buffer(buffer, std::mem::offset_of!(MaterialParams, texgen) as u64 + 8, bytemuck::bytes_of(&v));
        }
    }

    /// The car's light levels on its light lenses (GU-172): each class setup's `basecolor` and ambient lift.
    pub fn set_car_lights(&self, queue: &wgpu::Queue, id: ModelId, levels: &mc3_assets::LightLevels) {
        let Some(model) = self.models.get(id.0) else { return };
        for (light, buffer, own) in &model.light_params {
            let (tint, lift) = light.state(levels, *own);
            queue.write_buffer(buffer, std::mem::offset_of!(MaterialParams, tint) as u64, bytemuck::bytes_of(&tint));
            queue.write_buffer(buffer, std::mem::offset_of!(MaterialParams, texgen) as u64 + 12, bytemuck::bytes_of(&lift));
        }
    }

    /// The car's `brakeTemp` (0..1) on its brake discs (the class draws FUN_003B9848 / FUN_003B9E40).
    pub fn set_brake_temp(&self, queue: &wgpu::Queue, id: ModelId, temp: f32) {
        let Some(model) = self.models.get(id.0) else { return };
        for (shader, buffer, installed) in &model.brake_params {
            let mut params = *installed;
            let ([r, g, b], lift) = shader.glow(temp);
            params.tint = mc3_assets::wheel_scale([r, g, b, 1.0], params.tint[3]);
            params.texgen[3] = lift;
            // The bikes' passes 1 and 3: basecolor alpha ((int)(t · 255) + 1) >> 1 of 128, so a cold ring shows nothing
            // (seen on the PS2, GU-169).
            params._pad[2] = (((temp * 255.0) as i32 + 1) >> 1) as f32 / 128.0;
            queue.write_buffer(buffer, 0, bytemuck::bytes_of(&params));
        }
    }

    /// The car's glass colour and Fresnel terms (`vinyl::WINDOW_FRESNEL`), as the car update writes them.
    pub fn set_windows(&self, queue: &wgpu::Queue, id: ModelId, tint: [f32; 4], fresnel: [f32; 4]) {
        let Some(model) = self.models.get(id.0) else { return };
        for (buffer, _) in &model.window_params {
            queue.write_buffer(buffer, std::mem::offset_of!(MaterialParams, tint) as u64, bytemuck::bytes_of(&tint));
            queue.write_buffer(buffer, std::mem::offset_of!(MaterialParams, texgen) as u64, bytemuck::bytes_of(&fresnel));
        }
    }

    /// None restores the installed glass colour after leaving the Paint Shop row.
    pub fn set_window_tint(&self, queue: &wgpu::Queue, id: ModelId, tint: Option<[f32; 4]>) {
        if let Some(model) = self.models.get(id.0) {
            for (buffer, installed) in &model.window_params {
                queue.write_buffer(buffer, std::mem::offset_of!(MaterialParams, tint) as u64,
                    bytemuck::bytes_of(tint.as_ref().unwrap_or(installed)));
            }
        }
    }
}

impl GpuModel {
    /// Buffer slot `slot`'s prop fades (`Renderer::set_view_fades`).
    fn fade(&self, slot: usize) -> [f32; FADE_VIEWS] {
        self.fades.get(slot).copied().unwrap_or([1.0; FADE_VIEWS])
    }

    /// Recomputes the batches' world boxes from new instance transforms (indexed like the scene's instances).
    fn update_bounds(&self, transforms: &[Mat4]) {
        for b in &self.batches {
            let slots = &self.order[b.instances.start as usize..b.instances.end as usize];
            let mut bounds = world_bounds(self.primitives[b.primitive].bounds.get(), slots.iter().map(|&i| &transforms[i]));
            if self.dent.is_some() {
                // The carpaint morph moves a vertex by at most 127.5 / 255 per axis (dent table ≤ 1 / 255).
                bounds = (bounds.0 - Vec3::splat(0.5), bounds.1 + Vec3::splat(0.5));
            }
            b.bounds.set(bounds);
        }
    }
}

/// Handle to a model added to the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelId(usize);

/// Where a non-city model draws in the frame, as the PS2's renderer registry (FUN_0024A770 into DAT_00615B08, run by
/// the scene loop FUN_0024A810 pass by pass, slot by slot) and the view draw FUN_005116C0 draw it (GU-125, models.md
/// "Frame draw sites").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Site {
    /// With the other unplaced non-city models, after the city's opaque slot (and the cars and the pass-0x20 models,
    /// which their own flags place).
    #[default]
    Main,
    /// Scene pass 8 at renderer slot `n`: slot 1 the road reflector studs (FUN_001DA940, mask 8) before the city's
    /// decal slots 2 and 3, slot 8 the pedestrians (the peds pack's renderer, mask 8) after them.
    Pass8(u8),
    /// A rider (and its novelty head), drawn by its bike's pass-0x100 draw right after the bike's body (FUN_002FD818
    /// → the rider's vt+0x14 FUN_002E97A8 at 0x2FF1BC), every sweep in that one draw.
    Rider(ModelId),
    /// After the scene loop, before the race's markers (the view draw's body chunks, FUN_001BF960 at 0x511BB8).
    AfterScene,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelPart { Rim, Insert, Caliper, Chrome, Exhaust }

struct Pipelines {
    sky: wgpu::RenderPipeline,
    opaque: wgpu::RenderPipeline,
    /// `ambient_body`: (Cd − Cs)·As + Cs, z write (Pass::BaseColor).
    base_color: wgpu::RenderPipeline,
    additive: wgpu::RenderPipeline,
    additive_culled: wgpu::RenderPipeline,
    icon: wgpu::RenderPipeline,
    /// The marker draw's passes (unfogged; mc3_assets::Pass::Marker*).
    marker_flare: wgpu::RenderPipeline,
    marker_add: wgpu::RenderPipeline,
    marker_stripe: wgpu::RenderPipeline,
    /// `flag_icon.shadert`'s passes 0..3 per `mc3_assets::FlagDepth` (Pass::Flag).
    flag: [[wgpu::RenderPipeline; 4]; 3],
    icon_always: wgpu::RenderPipeline,
    /// [`DynKind::AdditiveWrap`].
    additive_wrap: wgpu::RenderPipeline,
    blend_pass: wgpu::RenderPipeline,
    /// City props: alpha test GREATER AREF 0x2D (FUN_0038BE98).
    prop_pass: wgpu::RenderPipeline,
    prop_default: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    /// City water's pass 1 (`colorwrite a`), alpha and depth before `water`'s colour (GU-128, scene.wgsl `fs_water_alpha`).
    water_alpha: wgpu::RenderPipeline,
    /// The alpha-only draw of `Batch::frame_alpha` batches: open and with back faces culled.
    frame_alpha: [wgpu::RenderPipeline; 2],
    /// The AA1 coverage edge draw of `Batch::aa1` batches (GU-126 / GU-127, scene.wgsl `vs_aa1_edge`): by the
    /// material's alpha test (0 ALWAYS, `fs_aa1_edge`; 1 As = 0 dropped, `fs_aa1_edge_source`), then open / back
    /// faces culled. (Cs − Cd)·coverage + Cd, colour only, no depth write, LEQUAL.
    aa1_edge: [[wgpu::RenderPipeline; 2]; 2],
    /// Flare cards (`city_flarebg.shadert`: blendset normal, alphafunc less 0 + failalpha rgbaonly = colour, no depth).
    card_pass: wgpu::RenderPipeline,
    /// `train.shadert` (GU-22): base pass, then the diffuse with alpharef 5 / failalpha depthonly.
    train_pass: wgpu::RenderPipeline,
    train_alpha: wgpu::RenderPipeline,
    /// The city blend pass (0x40) uses its own reference, DAT_00615B3C.
    city_blend_pass: wgpu::RenderPipeline,
    city_blend_fail: wgpu::RenderPipeline,
    /// The city's decal slot (pass 0x8): the opaque draw with the slot's base colour alpha 0 written as the frame alpha.
    decal: wgpu::RenderPipeline,
    translucent: wgpu::RenderPipeline,
    overwrite: wgpu::RenderPipeline,
    template_blend_z: wgpu::RenderPipeline,
    template_blend_noz: wgpu::RenderPipeline,
    template_test_z: wgpu::RenderPipeline,
    template_fail: wgpu::RenderPipeline,
    /// `template_blend_z` / `template_test_z` without the frame alpha write (template 6 `doublesided`'s
    /// `colorwrite rgb`, `Batch::rgb_only`); the template's no-z and fail pipelines write colour only already.
    template_blend_z_rgb: wgpu::RenderPipeline,
    /// `decal` without the frame alpha write (`city_specular`, drawn in the decal slot, `Batch::rgb_only`).
    decal_rgb: wgpu::RenderPipeline,
    template_test_z_rgb: wgpu::RenderPipeline,
    cutout_pass: wgpu::RenderPipeline,
    cutout_fail: wgpu::RenderPipeline,
    /// city_window_cutout in the decal slot (no blend).
    cutout_decal_pass: wgpu::RenderPipeline,
    cutout_decal_fail: wgpu::RenderPipeline,
    /// `.type` material states (mc3_assets::gs, R-08): normal blend without alpha test, with / without z write.
    type_blend_always: wgpu::RenderPipeline,
    type_blend_always_noz: wgpu::RenderPipeline,
    /// Cs, alpha test GREATER 2 / 128, failing texels dropped, no culling (`train_people`).
    type_cutout: wgpu::RenderPipeline,
    /// Cs, GREATER 2 / 128, back faces culled; failing texels write depth only (AFAIL ZB_ONLY, `train_inside`).
    type_cutout_culled: wgpu::RenderPipeline,
    type_cutout_depth: wgpu::RenderPipeline,
    /// Cs, As = 0 dropped, z write (`aa_trim`, `aa_chrome`).
    type_source: wgpu::RenderPipeline,
    /// Normal blend, GEQUAL 16 / 128 with depth; failing texels blend without (`lit_textured`, AFAIL FB_ONLY).
    type_gequal_pass: wgpu::RenderPipeline,
    type_gequal_fail: wgpu::RenderPipeline,
    /// Dynamic quads (the roadside debris draw, FUN_001CEED0 pass 8): TEST ATE, ATST GREATER, AREF 5, AFAIL
    /// FB_ONLY, ZTST GEQUAL; ZBUF write on; ALPHA 0x44 (normal blend); frame alpha masked. Drawn as a passing
    /// pass (blend + depth) and a failing pass (blend only).
    dynamic: wgpu::RenderPipeline,
    /// `Pass::Unfogged`: no fog, normal blend, alpha test GREATER 0, depth write.
    unfogged: wgpu::RenderPipeline,
    /// Stealth's cloaked car body (`distort.shadert`): the view copy at the distortion coordinates, normal blend,
    /// z test LEQUAL (`depthfunc closerequal`), depth write.
    cloak: wgpu::RenderPipeline,
    /// The same without depth write (ZMSK 1: the Shield's bubble).
    cloak_no_z: wgpu::RenderPipeline,
    dynamic_fail: wgpu::RenderPipeline,
    /// Dynamic sprites without alpha test and depth write (particle fog), normal / additive blend.
    sprite_blend: wgpu::RenderPipeline,
    /// `sprite_blend` without fog (`DynKind::BlendUnfogged`).
    sprite_unfogged: wgpu::RenderPipeline,
    sprite_additive: wgpu::RenderPipeline,
    /// With DLSS, `set_loose`'s layers: blended, blended without fog, additive, additive without fog.
    loose: [wgpu::RenderPipeline; 4],
    /// The breakable window's layers ([`DynKind::WindowPane`], [`DynKind::WindowShard`], [`DynKind::WindowSheen`]).
    window_pass: wgpu::RenderPipeline,
    window_fail: wgpu::RenderPipeline,
    shard_pass: wgpu::RenderPipeline,
    window_sheen: wgpu::RenderPipeline,
    color_filter: wgpu::RenderPipeline,
    /// The non-city models' passes with back faces culled (the car sweeps' cull 2, `Batch::cull`).
    culled: CulledPipelines,
    /// The non-city models' passes without the frame alpha write (`colorwrite rgb`, `Batch::rgb_only`): open and
    /// with back faces culled.
    rgb: [ModelPipelines; 2],
}

/// A set of the non-city models' passes (`Pipelines::rgb`).
struct ModelPipelines {
    blend_pass: wgpu::RenderPipeline,
    opaque: wgpu::RenderPipeline,
    translucent: wgpu::RenderPipeline,
    card_pass: wgpu::RenderPipeline,
    type_blend_always: wgpu::RenderPipeline,
    type_blend_always_noz: wgpu::RenderPipeline,
    type_cutout: wgpu::RenderPipeline,
    type_source: wgpu::RenderPipeline,
    type_gequal_pass: wgpu::RenderPipeline,
    type_gequal_fail: wgpu::RenderPipeline,
}

struct CulledPipelines {
    blend_pass: wgpu::RenderPipeline,
    opaque: wgpu::RenderPipeline,
    translucent: wgpu::RenderPipeline,
    card_pass: wgpu::RenderPipeline,
    type_blend_always: wgpu::RenderPipeline,
    type_blend_always_noz: wgpu::RenderPipeline,
    type_source: wgpu::RenderPipeline,
    type_gequal_pass: wgpu::RenderPipeline,
    type_gequal_fail: wgpu::RenderPipeline,
}

impl Pipelines {
    /// `pipeline` with back faces culled: its culled twin, or itself when it culls already or has none.
    fn culled<'a>(&'a self, pipeline: &'a wgpu::RenderPipeline) -> &'a wgpu::RenderPipeline {
        let c = &self.culled;
        [
            (&self.blend_pass, &c.blend_pass),
            (&self.opaque, &c.opaque),
            (&self.translucent, &c.translucent),
            (&self.card_pass, &c.card_pass),
            (&self.type_blend_always, &c.type_blend_always),
            (&self.type_blend_always_noz, &c.type_blend_always_noz),
            (&self.type_cutout, &self.type_cutout_culled),
            (&self.type_source, &c.type_source),
            (&self.type_gequal_pass, &c.type_gequal_pass),
            (&self.type_gequal_fail, &c.type_gequal_fail),
        ]
        .into_iter()
        .find(|(p, _)| std::ptr::eq(*p, pipeline))
        .map_or(pipeline, |(_, c)| c)
    }

    /// `pipeline` (open or culled) without the frame alpha write: its `rgb` twin, or itself when it has none.
    fn rgb_only<'a>(&'a self, pipeline: &'a wgpu::RenderPipeline) -> &'a wgpu::RenderPipeline {
        let (c, [o, oc]) = (&self.culled, &self.rgb);
        [
            (&self.blend_pass, &o.blend_pass),
            (&self.opaque, &o.opaque),
            (&self.translucent, &o.translucent),
            (&self.card_pass, &o.card_pass),
            (&self.type_blend_always, &o.type_blend_always),
            (&self.type_blend_always_noz, &o.type_blend_always_noz),
            (&self.type_cutout, &o.type_cutout),
            (&self.type_source, &o.type_source),
            (&self.type_gequal_pass, &o.type_gequal_pass),
            (&self.type_gequal_fail, &o.type_gequal_fail),
            (&c.blend_pass, &oc.blend_pass),
            (&c.opaque, &oc.opaque),
            (&c.translucent, &oc.translucent),
            (&c.card_pass, &oc.card_pass),
            (&c.type_blend_always, &oc.type_blend_always),
            (&c.type_blend_always_noz, &oc.type_blend_always_noz),
            (&self.type_cutout_culled, &oc.type_cutout),
            (&c.type_source, &oc.type_source),
            (&c.type_gequal_pass, &oc.type_gequal_pass),
            (&c.type_gequal_fail, &oc.type_gequal_fail),
            (&self.template_blend_z, &self.template_blend_z_rgb),
            (&self.template_test_z, &self.template_test_z_rgb),
            (&self.decal, &self.decal_rgb),
        ]
        .into_iter()
        .find(|(p, _)| std::ptr::eq(*p, pipeline))
        .map_or(pipeline, |(_, c)| c)
    }
}

/// The alpha the environment map's intensity sprite writes (FUN_00562F68 at 0x563210: colour alpha
/// ((int)(+0xB8 · 255) & 0xFF) + 1 >> 1, × the `none` texel 0x80 >> 7), as a 0..1 value of the target (1 = 0x80).
pub fn env_alpha(intensity: f32) -> f32 {
    ((((intensity * 255.0) as i32 & 0xFF) + 1) >> 1) as f32 / 128.0
}

/// One textured, vertex-coloured quad drawn as the strip 0-1-2-3 (corners in the PS2 strip order).
#[derive(Clone, Copy, Debug)]
pub struct DynQuad {
    pub corners: [Vec3; 4],
    pub uv: [[f32; 2]; 4],
    /// PS2 scale (1.0 = 0x80, neutral).
    pub color: [f32; 4],
}

/// One textured triangle with a colour per corner (PS2 scale: 1.0 = 0x80).
#[derive(Clone, Copy, Debug)]
pub struct DynTri {
    pub corners: [Vec3; 3],
    pub uv: [[f32; 2]; 3],
    pub colors: [[f32; 4]; 3],
}

/// How a dynamic layer is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynKind {
    /// Alpha test GREATER `alpha_ref` with AFAIL FB_ONLY and depth write (the roadside debris).
    AlphaTest,
    /// Normal blend, no depth write.
    Blend,
    /// As [`DynKind::Blend`], drawn with the VU fog bit clear (the falling rain and snow, FUN_00568BF0's
    /// FUN_0052EE00(0)).
    BlendUnfogged,
    /// Additive blend (Cs·As + Cd), no depth write.
    Additive,
    /// As [`DynKind::Additive`] with the VU fog bit clear (the explosions' flare, FUN_001C2700).
    AdditiveUnfogged,
    /// Additive blend (Cs·As + Cd) with COLCLAMP 0, so each quad's sum wraps past 255 (`fs_additive_wrap`), ZTST ALWAYS,
    /// no depth write, unfogged: the Disruptor's overlay, under FUN_0052F058(0). Drawn from the effect list only
    /// (`Renderer::set_effects`), each quad after its own copy of the frame.
    AdditiveWrap,
    /// The breakable window's pane (FUN_001C4E70 under FUN_001C2FC0's state): fogged, normal blend, alpha test
    /// against `alpha_ref` (passing texels write depth, failing ones colour only, AFAIL RGB_ONLY), frame alpha not
    /// written (FUN_0052EF40(1, 0)).
    WindowPane,
    /// The window's shards, pass 1: as [`DynKind::WindowPane`] with the passing texels' alpha written
    /// (FUN_0052EF40(1, 1)).
    WindowShard,
    /// The window's shards, pass 2: blend preset 7 (ALPHA 0x68, FIX 0x80: Cs + Cd), fogged, no depth write.
    WindowSheen,
}

/// Handle to a dynamic-quad layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DynLayerId(usize);

/// A dynamic-quad layer: one texture and a vertex / index buffer rebuilt each frame.
struct DynLayer {
    kind: DynKind,
    group: wgpu::BindGroup,
    /// What `group` binds besides the renderer's own, to make it again (`Renderer::reconfigure`).
    params: wgpu::Buffer,
    texture: wgpu::TextureView,
    identity: wgpu::Buffer,
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    index_count: u32,
    /// Drawn after the frame-buffer glow (`Renderer::set_after_glow`).
    after_glow: bool,
    /// Drawn after the sun (`Renderer::set_after_sun`).
    after_sun: bool,
    /// With DLSS, drawn past the upscale (`Renderer::set_loose`).
    loose: bool,
    /// Drawn into phase 4's target after the additive slot (`Renderer::set_reflection`).
    reflection: bool,
    /// Drawn in this view only (`Renderer::set_layer_view`); None = in every view.
    view: Option<usize>,
}

/// Immediate-mode fog setters between the particle draw and the holders (GU-162).
#[derive(Default, Clone, Copy)]
pub struct BoltState {
    pub snow: [bool; 4],
    pub explosion: bool,
    pub sparks: bool,
    pub pickup: bool,
}

impl BoltState {
    fn fog(self, view: usize, trail_point: bool, sun: bool) -> bool {
        // FUN_001D9558 sets bit 3. Each subsequent setter clears it.
        !(self.snow.get(view).copied().unwrap_or(false) || self.explosion || self.sparks
            || trail_point || sun || self.pickup)
    }
}

// Pass 8 slot 11 is separate from the four legacy layer stages.
const DEBRIS_STAGE: u8 = 4;

fn layer_stage(id: DynLayerId, debris: Option<DynLayerId>, normal: u8) -> u8 {
    if Some(id) == debris { DEBRIS_STAGE } else { normal }
}

impl DynLayer {
    /// 0: before the frame-buffer glow; 1: after it, before the sun; 2: after the sun; 3: phase 4's target.
    fn stage(&self) -> u8 {
        if self.reflection { 3 } else { self.after_glow as u8 + self.after_sun as u8 }
    }
}

/// Bytes per instance: a 4x4 matrix, an RGBA colour multiplier, the dent table (slot + 1, 0: no morph; a car
/// model's, `Renderer::set_model_dent`) and the light rig (0: the frame's car rig, k: object rig k − 1,
/// `Renderer::set_object_rigs`).
const INSTANCE_STRIDE: u64 = 104;
/// The most samples of the textures' anisotropic filtering.
pub const MAX_ANISOTROPY: u16 = 16;
/// The views with a prop fade of their own (`Renderer::set_view_fades`).
pub const FADE_VIEWS: usize = 4;
/// The fades' place in an instance's data, in floats.
const FADE_OFFSET: usize = 22;

/// The overlay pass's frame values: no fog, and the overlay's own rig (or none), so the models are drawn as their
/// materials say.
fn overlay_uniform(uniform: FrameUniform, frame: &Frame, view_proj: Mat4) -> FrameUniform {
    FrameUniform { view_proj: zbuf::frame_depth(view_proj).to_cols_array(), fog: [0.0, 1.0, 0.0, 0.0], car_rig: rig_rows(frame.overlay_rig), picture: [uniform.picture[0], 0.0, 0.0, 0.0], ..uniform }
}

fn instance_data(transform: &Mat4, color: [f32; 4], dent: Option<u8>, rig: u32, fade: [f32; FADE_VIEWS]) -> [f32; 26] {
    let mut d = [0.0; 26];
    d[..16].copy_from_slice(&transform.to_cols_array());
    d[16..20].copy_from_slice(&color);
    d[20] = dent.map_or(0.0, |s| s as f32 + 1.0);
    d[21] = rig as f32;
    d[FADE_OFFSET..].copy_from_slice(&fade);
    d
}

pub struct Renderer {
    pipelines: Pipelines,
    camera_buffer: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    overlay_buffer: wgpu::Buffer,
    overlay_group: wgpu::BindGroup,
    /// A split view's clear colour, drawn through the colour-filter pipeline into its rectangle.
    clear_buffer: wgpu::Buffer,
    clear_group: wgpu::BindGroup,
    /// `rider_stealth.shadert`'s material (`rider::stealth`): its texture slot holds a clear texel, so where the view
    /// drew no environment map the pass adds nothing.
    stealth_group: wgpu::BindGroup,
    material_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// The PS2 look's textures use the PS2's own stored mip levels where a texture has them (F-05, R-23).
    ps2_mips: bool,
    /// The objects' own light rigs (`set_object_rigs`), as the frame uniform's rows.
    object_rigs: [[[f32; 4]; 8]; OBJECT_RIGS],
    white: wgpu::TextureView,
    models: Vec<GpuModel>,
    pub color_format: wgpu::TextureFormat,
    /// MSAA sample count (1 = off); the frame is resolved into the output view.
    pub samples: u32,
    /// Scene resolution relative to the output (R-22); != 1 renders offscreen and scales in the post pass.
    pub render_scale: f32,
    /// A fixed scene size (the PS2 look, R-23: 512 x 448) stretched to the output in the post pass; overrides
    /// `render_scale`.
    pub fixed_size: Option<(u32, u32)>,
    /// Per-pass GPU timestamps (T-09, `--bench`), when set.
    pub gpu_timer: Option<GpuTimer>,
    /// Model draw calls of the last frame after culling.
    drawn: std::cell::Cell<usize>,
    /// FXAA in the post pass.
    pub fxaa: bool,
    /// The PC-only picture options (`enhance`), taken up by `create_targets`.
    pub enhance: enhance::Enhance,
    /// The textures' anisotropic filtering, 1 (off)..16 (`use_anisotropy`; the PS2 look has none).
    anisotropy: u16,
    enhance_pipelines: enhance::EnhancePipelines,
    /// PC-only (PC-08): DLSS and its mode, with the motion pass. None: off, and nothing of it runs.
    dlss: Option<Dlss>,
    /// The frames drawn so far.
    frame: std::cell::Cell<u64>,
    post_pipeline: wgpu::RenderPipeline,
    level_pipeline: wgpu::RenderPipeline,
    /// The present's vertex colour ([`display_level`]) for the frames drawn from now on.
    pub display_level: u8,
    /// Per view (the index in `render_views`): the cars' paint maps to draw before it.
    pub paint: Vec<Vec<PaintDraw>>,
    paint_pipeline: wgpu::RenderPipeline,
    paint_layout: wgpu::BindGroupLayout,
    post_layout: wgpu::BindGroupLayout,
    /// The clamping sampler (`ModelBuilder::clamp_sampler`).
    clamp_sampler: wgpu::Sampler,
    post_sampler: wgpu::Sampler,
    /// The cloak's view copy into its 256 × 256 render texture (`fs_grab`).
    grab_pipeline: wgpu::RenderPipeline,
    grab_layout: wgpu::BindGroupLayout,
    /// The whole frame copied for [`DynKind::AdditiveWrap`], and the layout its shader reads the copy through.
    frame_copy_pipeline: wgpu::RenderPipeline,
    frame_copy_layout: wgpu::BindGroupLayout,
    loose_layout: wgpu::BindGroupLayout,
    dynamic: Vec<DynLayer>,
    /// The view draw's effects after the pickups, in order (`set_effects`).
    effects: Vec<Effect>,
    bolt_state: BoltState,
    traffic: Vec<(ModelId, usize)>,
    debris: Option<DynLayerId>,
    env: EnvTarget,
    reflect: ReflectTarget,
    glow: GlowPipelines,
    sun: SunPipelines,
    sos: sos::SosPipelines,
    cone: headlight::ConePipelines,
    /// The player's headlight cone (`set_headlight_cone`).
    cone_draw: Option<headlight::ConeDraw>,
    /// `fx_hlight_glow` as the sun's group 1 (`set_sun_texture`), and its texture.
    sun_glow: Option<(wgpu::BindGroup, wgpu::TextureView)>,
    /// The light trails' pipelines and `led` target, and this frame's draw (`set_trails`).
    trails: trails::TrailPipelines,
    trail_draw: Option<trails::TrailDraw>,
    /// The traffic cars and trains the sense of speed's source takes (`set_sos_movers`).
    sos_movers: Option<sos::MoverDraws>,
}

/// The frame-buffer glow's passes (`fbglow`, fbglow.wgsl): four into the work textures, the composite into the scene.
struct GlowPipelines {
    layout: wgpu::BindGroupLayout,
    /// The work textures' sampling: bilinear, clamped (TEX1 0x120, CLAMP 5).
    sampler: wgpu::Sampler,
    copy: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    blur_h: wgpu::RenderPipeline,
    blur_v: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    /// Phase 4's sprites (`fs_glow_phase4`) into the scene-sized texture, and that into the scene.
    phase4: wgpu::RenderPipeline,
    alpha: wgpu::RenderPipeline,
}

impl GlowPipelines {
    fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat, samples: u32) -> GlowPipelines {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("fbglow.wgsl"), source: wgpu::ShaderSource::Wgsl(include_str!("fbglow.wgsl").into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fbglow"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("fbglow"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let make = |label: &str, entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>, write_mask: wgpu::ColorWrites, scene: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_glow"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                // The composite draws in the scene's pass (its depth attachment, its samples), untested.
                depth_stencil: scene.then(|| wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: if scene { samples } else { 1 }, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let work = wgpu::TextureFormat::Rgba8Unorm;
        // Mode 7: Cs + Cd (ALPHA 0x68, FIX 0x80), the colour only.
        let add = wgpu::BlendState { color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add }, alpha: wgpu::BlendComponent::REPLACE };
        GlowPipelines {
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            copy: make("fbglow-copy", "fs_glow_copy", work, None, wgpu::ColorWrites::ALL, false),
            down: make("fbglow-down", "fs_glow_down", work, None, wgpu::ColorWrites::ALL, false),
            blur_h: make("fbglow-blur-h", "fs_glow_blur_h", work, None, wgpu::ColorWrites::ALL, false),
            blur_v: make("fbglow-blur-v", "fs_glow_blur_v", work, None, wgpu::ColorWrites::ALL, false),
            composite: make("fbglow-composite", "fs_glow_composite", color_format, Some(add), wgpu::ColorWrites::COLOR, true),
            phase4: make("fbglow-phase4", "fs_glow_phase4", work, None, wgpu::ColorWrites::ALL, false),
            // Phase 4's sprites into the scene: the colour added, the alpha replaced.
            alpha: make("fbglow-phase4-sprites", "fs_glow_alpha", color_format, Some(wgpu::BlendState { color: add.color, alpha: wgpu::BlendComponent::REPLACE }), wgpu::ColorWrites::ALL, true),
            layout,
        }
    }

    /// The work textures and bind groups for a scene target.
    fn targets(&self, device: &wgpu::Device, scene: &wgpu::TextureView, reflect: &wgpu::TextureView, size: (u32, u32)) -> GlowTargets {
        let work = |label: &str, n: u32| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let copy = work("fbglow +8", fbglow::COPY_SIZE);
        let alpha = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("phase 4 alpha"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let b = work("fbglow +0x1C", fbglow::WORK_SIZE);
        let c = work("fbglow +0x20", fbglow::WORK_SIZE);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("fbglow"), size: std::mem::size_of::<fbglow::GlowUniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = |src: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fbglow"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(reflect) },
                ],
            })
        };
        let groups = [group(scene), group(&copy), group(&b), group(&c), group(&alpha)];
        GlowTargets { size, buffer, copy, b, c, alpha, groups }
    }

    /// Phase 4's sprites: the reflection target's colour × the frame alpha to add, and the scene's alpha where it is
    /// below 0x80, else the target's, into the alpha texture (`fs_glow_phase4`); the caller then draws it into the
    /// scene with `alpha` and group 4.
    fn phase4(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, t: &GlowTargets, g: Option<&fbglow::FbGlow>) {
        // The glow's chain (when it runs) writes the same uniform; only the scene size is read here.
        let u = match g {
            Some(g) => fbglow::GlowUniform::new(g, t.size),
            None => fbglow::GlowUniform { scene: [t.size.0 as f32, t.size.1 as f32, 0.0, 0.0], ..bytemuck::Zeroable::zeroed() },
        };
        queue.write_buffer(&t.buffer, 0, bytemuck::bytes_of(&u));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("phase 4 alpha"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &t.alpha,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.phase4);
        pass.set_bind_group(0, &t.groups[0], &[]);
        pass.draw(0..3, 0..1);
    }

    /// Steps 1..5 into the work textures (the composite is drawn in the scene pass after them).
    fn run(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, t: &GlowTargets, g: &fbglow::FbGlow) {
        queue.write_buffer(&t.buffer, 0, bytemuck::bytes_of(&fbglow::GlowUniform::new(g, t.size)));
        for (target, pipeline, group) in [(&t.copy, &self.copy, 0), (&t.b, &self.down, 1), (&t.c, &self.blur_h, 2), (&t.b, &self.blur_v, 3)] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fbglow"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &t.groups[group], &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// The glow's work textures for one scene target: the 256 × 256 copy (+8), the two 128 × 128 buffers (+0x1C, +0x20),
/// the uniform and the groups reading the scene, the copy, +0x1C and +0x20.
struct GlowTargets {
    size: (u32, u32),
    buffer: wgpu::Buffer,
    copy: wgpu::TextureView,
    b: wgpu::TextureView,
    c: wgpu::TextureView,
    /// Phase 4's new frame alpha (scene size).
    alpha: wgpu::TextureView,
    groups: [wgpu::BindGroup; 5],
}

/// The sun's passes (`sun`, sun.wgsl): the occlusion quads, the disc and the billboard in the scene pass, the chain's
/// sprites into the work texture.
struct SunPipelines {
    layout: wgpu::BindGroupLayout,
    glow_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    clear: wgpu::RenderPipeline,
    mark: wgpu::RenderPipeline,
    disc_alpha: wgpu::RenderPipeline,
    disc: wgpu::RenderPipeline,
    billboard: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
}

impl SunPipelines {
    fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat, samples: u32) -> SunPipelines {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sun.wgsl"), source: wgpu::ShaderSource::Wgsl(include_str!("sun.wgsl").into()) });
        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let samp = |binding| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("sun"), entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT), tex(1), samp(2)] });
        let glow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("sun glow"), entries: &[tex(0), samp(1)] });
        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sun"), bind_group_layouts: &[Some(&layout), Some(&glow_layout)], immediate_size: 0 });
        let work_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sun work"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        // In the scene pass: no z write (FUN_0052EE80(0)); ZTST ALWAYS or GEQUAL (the port's LessEqual).
        let scene = |label: &str, entry: &str, blend: Option<wgpu::BlendState>, write_mask: wgpu::ColorWrites, compare: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&scene_layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_sun"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: color_format, blend, write_mask })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let work = |label: &str, entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&work_layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_work"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    // FBMSK alpha only (FUN_0052EF40(0, 1) while mcGlow +0x2C0 is clear, its only value).
                    targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALPHA })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::{BlendComponent, BlendFactor, BlendOperation, BlendState, ColorWrites, CompareFunction};
        // ALPHA_1 0x58: Cs·Ad + Cd (the frame alpha 1.0 = 0x80); the alpha written is As.
        let dest_alpha = BlendState { color: BlendComponent { src_factor: BlendFactor::DstAlpha, dst_factor: BlendFactor::One, operation: BlendOperation::Add }, alpha: BlendComponent::REPLACE };
        // FUN_0052ECB8(2): 0x48, Cs·As + Cd.
        let additive = BlendState { color: BlendComponent { src_factor: BlendFactor::SrcAlpha, dst_factor: BlendFactor::One, operation: BlendOperation::Add }, alpha: BlendComponent::REPLACE };
        SunPipelines {
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            clear: scene("sun-clear", "fs_sun_clear", None, ColorWrites::ALPHA, CompareFunction::Always),
            mark: scene("sun-mark", "fs_sun_mark", None, ColorWrites::ALPHA, CompareFunction::LessEqual),
            disc_alpha: scene("sun-disc-alpha", "fs_sun_disc_alpha", None, ColorWrites::ALPHA, CompareFunction::Always),
            disc: scene("sun-disc", "fs_sun_disc", Some(dest_alpha), ColorWrites::ALL, CompareFunction::Always),
            billboard: scene("sun-billboard", "fs_sun_billboard", Some(additive), ColorWrites::ALL, CompareFunction::LessEqual),
            copy: work("sun-copy", "fs_sun_copy"),
            down: work("sun-down", "fs_sun_down"),
            layout,
            glow_layout,
        }
    }

    /// The work texture (+0xA4), its scratch copy (the halvings read the last level from it), the uniform and the groups
    /// reading the scene, the scratch copy and the work texture.
    fn targets(&self, device: &wgpu::Device, scene: &wgpu::TextureView, size: (u32, u32)) -> SunTargets {
        let make = |label: &str, usage: wgpu::TextureUsages| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: sun::WORK_SIZE, height: sun::WORK_SIZE, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let work = make("sun +0xA4", wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let scratch = make("sun +0xA4 copy", wgpu::TextureUsages::COPY_DST);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("sun"), size: std::mem::size_of::<sun::SunUniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let work_view = work.create_view(&Default::default());
        let scratch_view = scratch.create_view(&Default::default());
        let group = |src: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("sun"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            })
        };
        let groups = [group(scene), group(&scratch_view), group(&work_view)];
        SunTargets { size, buffer, work, scratch, work_view, groups }
    }

    /// FUN_0024DEC8 (or the off-screen branch's clear): +0xA4 cleared to alpha 0, the frame copy, then each halving
    /// from a copy of the texture so far.
    fn run(&self, encoder: &mut wgpu::CommandEncoder, t: &SunTargets, s: &sun::SunDraw) {
        for k in 0..s.sprite_count.max(1) {
            if 0 < k {
                encoder.copy_texture_to_texture(
                    t.work.as_image_copy(),
                    t.scratch.as_image_copy(),
                    wgpu::Extent3d { width: sun::WORK_SIZE, height: sun::WORK_SIZE, depth_or_array_layers: 1 },
                );
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sun chain"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.work_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: if k == 0 { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if s.sprite_count == 0 {
                continue;
            }
            let [x0, y0, x1, y1] = s.sprites[k].dest.map(|v| v.clamp(0, sun::WORK_SIZE as i32) as u32);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
            pass.set_pipeline(if k == 0 { &self.copy } else { &self.down });
            pass.set_bind_group(0, &t.groups[if k == 0 { 0 } else { 1 }], &[]);
            let k = k as u32;
            pass.draw(0..3, k..k + 1);
        }
    }
}

/// The sun's work texture for one scene target.
struct SunTargets {
    size: (u32, u32),
    buffer: wgpu::Buffer,
    work: wgpu::Texture,
    scratch: wgpu::Texture,
    work_view: wgpu::TextureView,
    /// Group 0 with the scene, the scratch copy and the work texture as `src`.
    groups: [wgpu::BindGroup; 3],
}

/// The car environment map (`envmap`): its target, the frame uniform and group 0 of its own pass (a white texture in
/// place of the map), its pipelines and the backdrop's material group.
struct EnvTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// The map's depth (manager +0x2C).
    depth: wgpu::TextureView,
    /// The city objects' pipelines by pass (slot +0x14's materials, as the main view's decal slot draws them).
    city: Vec<(Pass, Vec<wgpu::RenderPipeline>, Vec<wgpu::RenderPipeline>)>,
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    sky: wgpu::RenderPipeline,
    backdrop_pipeline: wgpu::RenderPipeline,
    /// `fx_static_envmap_night` / `_garage` (manager +0x34) as group 1, when set.
    backdrop: Option<wgpu::BindGroup>,
    /// The glows (FUN_005641E8 → FUN_00254130): the colour draw (Cs·As + Cd, every fragment) and the alpha draw (As
    /// where it passes GREATER 0x20; AFAIL RGB_ONLY keeps the alpha elsewhere).
    glow_pipelines: [wgpu::RenderPipeline; 2],
    /// `fx_envmap_glow` (manager +0x30) and this frame's sprites, when set.
    glow: Option<EnvGlowLayer>,
    /// `__specular__` (FUN_003B5214): the 64 × 64 copy of the map, its pipeline and the map as group 1.
    specular: wgpu::TextureView,
    specular_pipeline: wgpu::RenderPipeline,
    specular_source: wgpu::BindGroup,
}

/// The environment map's glow sprites: `fx_envmap_glow` as group 1, an identity instance and the sprites' vertices
/// (corners in the map's NDC, `envmap::glow_triangles`).
struct EnvGlowLayer {
    group: wgpu::BindGroup,
    identity: wgpu::Buffer,
    vertices: Option<wgpu::Buffer>,
    count: u32,
}

/// The scene loop's phase-4 target (FUN_00562318 binds the environment manager's 256 × 256 colour target with the
/// main camera; glow.md "Phase 4"): only its alpha is modelled, for phase 4's alpha sprite (`fbglow`).
struct ReflectTarget {
    /// The resolved colour the sprites sample.
    view: wgpu::TextureView,
    /// With MSAA, the multisampled colour drawn into (resolved into `view`); the scene's pipelines draw here.
    msaa: Option<wgpu::TextureView>,
    /// The target's own depth (manager +0x2C, cleared with the colour by FUN_0052A3F8(1.0, 3, …)).
    depth: wgpu::TextureView,
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

/// Per-size render targets: depth and, with MSAA, the multisampled colour buffer; with a render scale or FXAA, the
/// scene texture the post pass reads.
/// PC-only (PC-08): DLSS as the renderer uses it.
struct Dlss {
    sdk: mc3_dlss::Sdk,
    mode: mc3_dlss::Mode,
    motion: motion::MotionPipelines,
}

/// What DLSS keeps for one set of targets.
struct DlssTargets {
    motion: motion::MotionTargets,
    /// The upscaled frame, at the output's size, and its depth buffer for the overlay models.
    output: wgpu::TextureView,
    overlay_depth: wgpu::TextureView,
    size: (u32, u32),
    mode: mc3_dlss::Mode,
    /// Made with the first frame.
    feature: std::cell::RefCell<Option<mc3_dlss::Feature>>,
    /// The views' cameras of the last frame, and those of the frame being drawn.
    cameras: std::cell::RefCell<[Vec<motion::Camera>; 2]>,
    /// Whether this frame follows from the last (no cut in any view).
    follows: std::cell::Cell<bool>,
    count: std::cell::Cell<u32>,
    last: std::cell::Cell<Option<mc3_assets::time::Instant>>,
}

impl Targets {
    /// With DLSS, the last frame's motion (Rg16Float, in render pixels).
    pub fn motion(&self) -> Option<&wgpu::Texture> {
        self.dlss.as_ref().map(|d| d.motion.motion.texture())
    }
}

impl DlssTargets {
    /// Starts a frame of these views: whether they follow from the last frame's.
    fn begin(&self, views: &[(Frame, Option<[f32; 4]>)]) {
        let mut c = self.cameras.borrow_mut();
        c.swap(0, 1);
        c[1] = views.iter().map(|(f, _)| motion::Camera::of(f)).collect();
        self.follows.set(c[0].len() == c[1].len() && !c[0].iter().zip(&c[1]).any(|(last, now)| now.cut(last)));
    }

    /// This frame's jitter in render pixels, y down.
    fn jitter(&self, render: (u32, u32)) -> [f32; 2] {
        mc3_dlss::jitter(self.count.get(), render, self.size)
    }
}

pub struct Targets {
    dlss: Option<DlssTargets>,
    enhance: enhance::EnhanceTargets,
    /// The picture options these targets were made for.
    options: enhance::Enhance,
    depth: wgpu::TextureView,
    msaa: Option<wgpu::TextureView>,
    scene: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    /// The post pass's [`PostUniform`].
    post_uniform: Option<wgpu::Buffer>,
    /// The scene target's size.
    size: (u32, u32),
    cloak: CloakTargets,
    glow: GlowTargets,
    sun: SunTargets,
    sos: sos::SosTargets,
    cone: headlight::ConeTargets,
    trails: trails::TrailTargets,
}

/// Stealth's cloak (abilities.md): the 256 × 256 render texture the view is copied into, its source and the cloaked
/// draw's material group.
struct CloakTargets {
    texture: wgpu::TextureView,
    /// With MSAA, the first scene pass resolves here so the copy can read it (else the copy reads the scene target).
    resolve: Option<wgpu::TextureView>,
    /// `fs_grab`'s group: the source and the view rectangle.
    grab_group: wgpu::BindGroup,
    /// The effects' copies (`Renderer::set_effects`): the same over the scene target, which every pass after the
    /// cars' resolves into (or is, without MSAA).
    late_grab_group: wgpu::BindGroup,
    rect: wgpu::Buffer,
    /// The frame's copy for [`DynKind::AdditiveWrap`] and the group its shader reads it through.
    frame_copy: (wgpu::TextureView, wgpu::BindGroup),
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostUniform {
    texel: [f32; 2],
    fxaa: u32,
    ps2: u32,
    level: f32,
    bloom: f32,
    sharpen: f32,
    pad: f32,
}

/// The vertex colour of the present's copy to the display buffer, 128 being the frame as drawn. Over a view the copy is
/// FUN_001DD580's (FUN_001DCD90): (0.5 + 0.5 × `Brightness`) × 255 cut to a byte, `Brightness` being the city
/// manager's +0x174 (parFileIO +0x134). Without a view it is FUN_005282E0's 0.5 × 255 (DAT_006F47E0).
pub fn display_level(brightness: Option<f32>) -> u8 {
    ((0.5 + 0.5 * brightness.unwrap_or(0.0)) * 255.0) as u8
}

impl Renderer {
    /// `samples`: MSAA sample count (1, 2, 4 or 8; values the adapter does not support for the format fall back
    /// to the largest supported count below them).
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, color_format: wgpu::TextureFormat, samples: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
        });
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        // The frame's uniform and the car environment map (`envmap`): the main passes bind the map, the map's own
        // pass a white texture.
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                texture_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // `__specular__`, the map's reduced copy (FUN_003B53A8).
                texture_entry(3),
            ],
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[
                // The vertex stage reads the flags (bit 9: the instance colour unused).
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                texture_entry(1),
                texture_entry(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene"),
            bind_group_layouts: &[Some(&camera_layout), Some(&material_layout)],
            immediate_size: 0,
        });

        // The depth `Renderer::set_loose`'s layers are tested against, and the sizes.
        let loose_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("loose"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                uniform_entry(1, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let loose_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("loose"), bind_group_layouts: &[Some(&camera_layout), Some(&material_layout), Some(&loose_layout)], immediate_size: 0 });
        // `fs_additive_wrap`'s copy of the frame.
        let frame_copy_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("frame copy"), entries: &[texture_entry(0)] });
        let wrap_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("additive-wrap"),
            bind_group_layouts: &[Some(&camera_layout), Some(&material_layout), Some(&frame_copy_layout)],
            immediate_size: 0,
        });

        const VERTEX_ATTRS: [wgpu::VertexAttribute; 6] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x2, 4 => Float32x2, 10 => Float32x4];
        // Instance: model matrix columns, then a colour multiplier (PS2 scale, 1 = neutral).
        const INSTANCE_ATTRS: [wgpu::VertexAttribute; 8] =
            wgpu::vertex_attr_array![5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4, 11 => Float32, 12 => Float32, 13 => Float32x4];
        // One pipeline per GS render state (city passes from FUN_00256268): fragment entry point (alpha test),
        // blend equation and depth write.
        let normal = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        // GS ALPHA (Cd − Cs)·As + Cs (city_window_cutout's ps2blend Cd Cs As Cs).
        let inverse = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::OneMinusSrcAlpha, dst_factor: wgpu::BlendFactor::SrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        // The normal blend with Cs·As formed by the fragment (scene.wgsl `gequal_out`; GU-127: `default_shiny(_rim)`'s
        // two passes summed before the GS's one clamp).
        let premultiplied = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        // Blend set 1 `add`: ALPHA 0x68 with FIX 0x80, Cs·FIX/0x80 + Cd = Cs + Cd.
        let add_one = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        // Cd·As + Cd with As in the fragment's colour (fs_dest_scaled).
        let dest_scaled = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let make_depth_in = |layout: &wgpu::PipelineLayout, label: &str, vs: &str, entry: &str, blend: Option<wgpu::BlendState>, depth_write: bool, cull: Option<wgpu::Face>, write_mask: wgpu::ColorWrites, compare: wgpu::CompareFunction| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &VERTEX_ATTRS,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: INSTANCE_STRIDE,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &INSTANCE_ATTRS,
                    }),
                ],
            },
            // Mirrored instances (negative determinant) flip winding; the PS2 data is drawn without culling, except
            // the passes whose shader says `cull back` (glTF counter-clockwise front faces).
            primitive: wgpu::PrimitiveState { cull_mode: cull, front_face: wgpu::FrontFace::Ccw, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: color_format, blend, write_mask })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let make_depth = |label: &str, vs: &str, entry: &str, blend: Option<wgpu::BlendState>, depth_write: bool, cull: Option<wgpu::Face>, write_mask: wgpu::ColorWrites, compare: wgpu::CompareFunction| make_depth_in(&layout, label, vs, entry, blend, depth_write, cull, write_mask, compare);
        // GU-126 / GU-127: the AA1 edge draw reads its own corners (`GpuEdgeVertex`: the vertex, then the triangle's
        // next and previous corner positions at locations 14 / 15), non-indexed.
        const EDGE_ATTRS: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x2, 4 => Float32x2, 10 => Float32x4, 14 => Float32x3, 15 => Float32x3];
        let make_edge = |label: &str, entry: &str, cull: Option<wgpu::Face>| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_aa1_edge"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuEdgeVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &EDGE_ATTRS,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: INSTANCE_STRIDE,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &INSTANCE_ATTRS,
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState { cull_mode: cull, front_face: wgpu::FrontFace::Ccw, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: Some(normal), write_mask: wgpu::ColorWrites::COLOR })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let make_full = |label: &str, vs: &str, entry: &str, blend: Option<wgpu::BlendState>, depth_write: bool, cull: Option<wgpu::Face>, write_mask: wgpu::ColorWrites| make_depth(label, vs, entry, blend, depth_write, cull, write_mask, wgpu::CompareFunction::LessEqual);
        let make_with = |label: &str, vs: &str, entry: &str, blend: Option<wgpu::BlendState>, depth_write: bool| make_full(label, vs, entry, blend, depth_write, None, wgpu::ColorWrites::ALL);
        let make = |label: &str, entry: &str, blend: Option<wgpu::BlendState>, depth_write: bool| make_with(label, "vs_main", entry, blend, depth_write);
        let filter_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("color-filter"),
            bind_group_layouts: &[Some(&camera_layout)],
            immediate_size: 0,
        });
        let color_filter = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("color-filter"),
            layout: Some(&filter_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_fullscreen"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_color_filter"),
                compilation_options: Default::default(),
                // FUN_0052EF40(1, 0): frame alpha not written.
                targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: Some(normal), write_mask: wgpu::ColorWrites::COLOR })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let rgb = |cull: Option<wgpu::Face>| {
            let m = |label: &str, entry: &str, blend: Option<wgpu::BlendState>, depth_write: bool| make_full(label, "vs_main", entry, blend, depth_write, cull, wgpu::ColorWrites::COLOR);
            ModelPipelines {
                blend_pass: m("blend-pass-rgb", "fs_blend_pass", Some(normal), true),
                opaque: m("opaque-rgb", "fs_opaque", None, true),
                translucent: m("translucent-rgb", "fs_translucent", Some(normal), true),
                card_pass: m("card-pass-rgb", "fs_translucent", Some(normal), false),
                type_blend_always: m("type-blend-always-rgb", "fs_blend_always", Some(normal), true),
                type_blend_always_noz: m("type-blend-always-noz-rgb", "fs_blend_always", Some(normal), false),
                type_cutout: m("type-cutout-rgb", "fs_type_cutout", None, true),
                type_source: m("type-source-rgb", "fs_type_source", None, true),
                type_gequal_pass: m("type-gequal-pass-rgb", "fs_type_gequal_pass", Some(premultiplied), true),
                type_gequal_fail: m("type-gequal-fail-rgb", "fs_type_gequal_fail", Some(premultiplied), false),
            }
        };
        let rgb = [rgb(None), rgb(Some(wgpu::Face::Back))];
        let pipelines = Pipelines {
            rgb,
            sky: make_with("sky", "vs_sky", "fs_opaque", None, false),
            opaque: make("opaque", "fs_opaque", None, true),
            base_color: make("base-color", "fs_base_color", Some(inverse), true),
            // The additive slot draws in phase 4, into the reflection target, so it writes no frame alpha (glow.md
            // "Phase 4"; its colour reaching the frame directly is R-16's interim).
            additive: make_full("additive", "vs_main", "fs_additive", Some(additive), false, None, wgpu::ColorWrites::COLOR),
            // `checkpoint_arrow.shadert` pass 2: Cs·As + Cd, `cull back`, `colorwrite rgb`, the default depth write.
            marker_flare: make_with("marker-flare", "vs_unfogged", "fs_blend_always", Some(normal), false),
            marker_add: make_with("marker-add", "vs_unfogged", "fs_blend_always", Some(add_one), true),
            marker_stripe: make_full("marker-stripe", "vs_unfogged", "fs_additive", Some(additive), true, Some(wgpu::Face::Back), wgpu::ColorWrites::COLOR),
            additive_culled: make_full("additive-culled", "vs_main", "fs_additive", Some(additive), true, Some(wgpu::Face::Back), wgpu::ColorWrites::COLOR),
            // `flag_icon.shadert`: normal blend (rgba), `ps2blend Cd 0 As Cd` (rgb), normal blend (rgb), `colorwrite a`.
            flag: [(true, wgpu::CompareFunction::LessEqual), (false, wgpu::CompareFunction::LessEqual), (false, wgpu::CompareFunction::Always)].map(|(write, compare)| {
                let pass = |entry: &str, blend: wgpu::BlendState, mask: wgpu::ColorWrites| make_depth("flag-icon", "vs_unfogged", entry, Some(blend), write, None, mask, compare);
                [
                    pass("fs_blend_always", normal, wgpu::ColorWrites::ALL),
                    pass("fs_dest_scaled", dest_scaled, wgpu::ColorWrites::COLOR),
                    pass("fs_blend_always", normal, wgpu::ColorWrites::COLOR),
                    pass("fs_blend_always", normal, wgpu::ColorWrites::ALPHA),
                ]
            }),
            // The racers' world icons (FUN_002FF480): Cs·As + Cd, no z write, unfogged; ZTST 2 or 1 (always).
            icon: make_depth("icon", "vs_unfogged", "fs_additive", Some(additive), false, None, wgpu::ColorWrites::ALL, wgpu::CompareFunction::LessEqual),
            icon_always: make_depth("icon-always", "vs_unfogged", "fs_additive", Some(additive), false, None, wgpu::ColorWrites::ALL, wgpu::CompareFunction::Always),
            additive_wrap: make_depth_in(&wrap_layout, "additive-wrap", "vs_unfogged", "fs_additive_wrap", None, false, None, wgpu::ColorWrites::ALL, wgpu::CompareFunction::Always),
            blend_pass: make("blend-pass", "fs_blend_pass", Some(normal), true),
            prop_pass: make_with("prop-pass", "vs_prop", "fs_prop_pass", Some(normal), true),
            prop_default: make_with("prop-default", "vs_prop_default", "fs_base_color", Some(inverse), true),
            // Passes 2 / 3 are `colorwrite rgb` (city.md "Water"): the colour only; pass 1's alpha follows (GU-128).
            water: make_full("water", "vs_main", "fs_water", Some(normal), true, None, wgpu::ColorWrites::COLOR),
            water_alpha: make_full("water-alpha", "vs_main", "fs_water_alpha", None, true, None, wgpu::ColorWrites::ALPHA),
            frame_alpha: [None, Some(wgpu::Face::Back)].map(|cull| make_full("frame-alpha", "vs_main", "fs_frame_alpha", None, false, cull, wgpu::ColorWrites::ALPHA)),
            aa1_edge: ["fs_aa1_edge", "fs_aa1_edge_source"].map(|entry| [None, Some(wgpu::Face::Back)].map(|cull| make_edge("aa1-edge", entry, cull))),
            card_pass: make("card-pass", "fs_translucent", Some(normal), false),
            // train.shadert: pass 3 writes Cs where its alpha passes, else pass 1 blends normally (both write depth).
            train_pass: make_full("train-pass", "vs_main", "fs_train", Some(normal), true, None, wgpu::ColorWrites::COLOR),
            train_alpha: make_full("train-alpha", "vs_main", "fs_train_alpha", None, false, None, wgpu::ColorWrites::ALPHA),
            city_blend_pass: make("city-blend-pass", "fs_city_blend_pass", Some(normal), true),
            // AFAIL RGB only: a failing texel keeps the frame alpha.
            city_blend_fail: make_full("city-blend-fail", "vs_main", "fs_city_blend_fail", Some(normal), false, None, wgpu::ColorWrites::COLOR),
            decal: make("decal", "fs_decal", None, true),
            decal_rgb: make_full("decal-rgb", "vs_main", "fs_decal", None, true, None, wgpu::ColorWrites::COLOR),
            translucent: make("translucent", "fs_translucent", Some(normal), true),
            // City road reflectors: in the decal slot (pass 8: ABE 0, so Cs; ALWAYS; z write), with their own
            // `colorwrite rgba` and basecolor, so they write As (city.md "Road reflectors").
            overwrite: make("overwrite", "fs_opaque", None, true),
            // City class-2 templates (normal blend, alpha test GREATER 22, failing texels discarded), by slot.
            template_blend_z: make("template-blend-z", "fs_template_pass", Some(normal), true),
            template_blend_noz: make_full("template-blend-noz", "vs_main", "fs_template_pass", Some(normal), false, None, wgpu::ColorWrites::COLOR),
            template_test_z: make("template-test-z", "fs_template_pass", None, true),
            template_blend_z_rgb: make_full("template-blend-z-rgb", "vs_main", "fs_template_pass", Some(normal), true, None, wgpu::ColorWrites::COLOR),
            template_test_z_rgb: make_full("template-test-z-rgb", "vs_main", "fs_template_pass", None, true, None, wgpu::ColorWrites::COLOR),
            // Blend slot: failing texels still write colour (AFAIL RGB only), not depth.
            template_fail: make_full("template-fail", "vs_main", "fs_template_fail", Some(normal), false, None, wgpu::ColorWrites::COLOR),
            // city_window_cutout: (Cd − Cs)·As + Cs = Cs·(1 − As) + Cd·As.
            cutout_pass: make("cutout-pass", "fs_cutout_pass", Some(inverse), true),
            cutout_fail: make("cutout-fail", "fs_cutout_fail", Some(inverse), false),
            cutout_decal_pass: make("cutout-decal-pass", "fs_cutout_pass", None, true),
            cutout_decal_fail: make("cutout-decal-fail", "fs_cutout_fail", None, false),
            type_blend_always: make("type-blend-always", "fs_blend_always", Some(normal), true),
            type_blend_always_noz: make("type-blend-always-noz", "fs_blend_always", Some(normal), false),
            type_cutout: make("type-cutout", "fs_type_cutout", None, true),
            type_cutout_culled: make_full("type-cutout-culled", "vs_main", "fs_type_cutout", None, true, Some(wgpu::Face::Back), wgpu::ColorWrites::ALL),
            type_source: make("type-source", "fs_type_source", None, true),
            type_gequal_pass: make("type-gequal-pass", "fs_type_gequal_pass", Some(premultiplied), true),
            type_gequal_fail: make("type-gequal-fail", "fs_type_gequal_fail", Some(premultiplied), false),
            type_cutout_depth: make_full("type-cutout-depth", "vs_main", "fs_type_cutout_fail", None, true, Some(wgpu::Face::Back), wgpu::ColorWrites::empty()),
            // The debris draws with the VU fog bit clear (GU-26): pass 4 ends with FUN_00253F48 setting it off
            // and no pass-8 object before slot 0xB sets it, so these layers are unfogged.
            dynamic: make_full("dynamic", "vs_unfogged", "fs_blend_pass", Some(normal), true, None, wgpu::ColorWrites::COLOR),
            unfogged: make_with("unfogged", "vs_unfogged", "fs_translucent", Some(normal), true),
            cloak: make_with("cloak", "vs_cloak", "fs_cloak", Some(normal), true),
            cloak_no_z: make_with("cloak-no-z", "vs_cloak", "fs_cloak", Some(normal), false),
            dynamic_fail: make_full("dynamic-fail", "vs_unfogged", "fs_alpha_fail", Some(normal), false, None, wgpu::ColorWrites::COLOR),
            sprite_blend: make("sprite-blend", "fs_translucent", Some(normal), false),
            sprite_unfogged: make_with("sprite-unfogged", "vs_unfogged", "fs_translucent", Some(normal), false),
            sprite_additive: make("sprite-additive", "fs_additive", Some(additive), false),
            loose: [("vs_main", "fs_loose_translucent", normal), ("vs_unfogged", "fs_loose_translucent", normal), ("vs_main", "fs_loose_additive", additive), ("vs_unfogged", "fs_loose_additive", additive)]
                .map(|(vs, fs, blend)| make_depth_in(&loose_pipeline_layout, "loose", vs, fs, Some(blend), false, None, wgpu::ColorWrites::ALL, wgpu::CompareFunction::Always)),
            window_pass: make_full("window-pass", "vs_main", "fs_blend_pass", Some(normal), true, None, wgpu::ColorWrites::COLOR),
            window_fail: make_full("window-fail", "vs_main", "fs_alpha_fail", Some(normal), false, None, wgpu::ColorWrites::COLOR),
            shard_pass: make("shard-pass", "fs_blend_pass", Some(normal), true),
            window_sheen: make("window-sheen", "fs_blend_always", Some(add_one), false),
            color_filter,
            culled: {
                let back = |label: &str, entry: &str, blend: Option<wgpu::BlendState>, depth_write: bool| make_full(label, "vs_main", entry, blend, depth_write, Some(wgpu::Face::Back), wgpu::ColorWrites::ALL);
                CulledPipelines {
                    blend_pass: back("blend-pass-culled", "fs_blend_pass", Some(normal), true),
                    opaque: back("opaque-culled", "fs_opaque", None, true),
                    translucent: back("translucent-culled", "fs_translucent", Some(normal), true),
                    card_pass: back("card-pass-culled", "fs_translucent", Some(normal), false),
                    type_blend_always: back("type-blend-always-culled", "fs_blend_always", Some(normal), true),
                    type_blend_always_noz: back("type-blend-always-noz-culled", "fs_blend_always", Some(normal), false),
                    type_source: back("type-source-culled", "fs_type_source", None, true),
                    type_gequal_pass: back("type-gequal-pass-culled", "fs_type_gequal_pass", Some(premultiplied), true),
                    type_gequal_fail: back("type-gequal-fail-culled", "fs_type_gequal_fail", Some(premultiplied), false),
                }
            },
        };

        let white = texture(device, queue, 1, 1, &[255, 255, 255, 255]).1;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: MAX_ANISOTROPY,
            ..Default::default()
        });
        let stealth_group = {
            let clear = texture(device, queue, 1, 1, &[0, 0, 0, 0]).1;
            let params = rider_params(&rider::stealth(Distort::CLOAK.second), STEALTH_FLAGS);
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("rider-stealth"), contents: bytemuck::bytes_of(&params), usage: wgpu::BufferUsages::UNIFORM });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rider-stealth"),
                layout: &material_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&clear) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&white) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            })
        };
        // `__envmap__` (FUN_00561540): 256 × 256, 32-bit; sampled through TEX0 TCC 1 / TFX modulate, TEX1 0x121
        // (bilinear, level 0 only) and CLAMP 0 (repeat) (FUN_002B9070).
        let env_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("__envmap__"),
            size: wgpu::Extent3d { width: envmap::SIZE, height: envmap::SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: ENV_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let env_view = env_texture.create_view(&Default::default());
        // `__envmap__` and `__metalflake__` clamp: their set-ups call the texture's vt+0x40(1, 1) (FUN_00561540, FUN_002CD0E0),
        // and every car draw list in the gar_n0 and p2s_sw saves binds them with CLAMP_1 = 5.
        let env_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let frame_buffer = |label: &str| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<FrameUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        // `__specular__` (FUN_003B5214): a 64 × 64, 32-bit render texture made by the same texture-manager create as
        // the map (FUN_002B9CC8 → FUN_002B9070), so sampled the same way.
        let specular_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("__specular__"),
            size: wgpu::Extent3d { width: envmap::SPECULAR_SIZE, height: envmap::SPECULAR_SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: ENV_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let specular_view = specular_texture.create_view(&Default::default());
        let frame_group = |label: &str, buffer: &wgpu::Buffer, env: &wgpu::TextureView, specular: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &camera_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(env) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&env_sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(specular) },
                ],
            })
        };
        let camera_buffer = frame_buffer("camera");
        let camera_group = frame_group("camera", &camera_buffer, &env_view, &specular_view);
        let overlay_buffer = frame_buffer("overlay camera");
        let overlay_group = frame_group("overlay camera", &overlay_buffer, &env_view, &specular_view);
        let clear_buffer = frame_buffer("view clear");
        let clear_group = frame_group("view clear", &clear_buffer, &env_view, &specular_view);
        // Phase 4's target in the scene's format and samples, so the scene's pipelines draw into it.
        let reflect_texture = |label: &str, format: wgpu::TextureFormat, sample_count: u32| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: envmap::SIZE, height: envmap::SIZE, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let reflect_view = reflect_texture("phase 4 target", color_format, 1);
        let reflect_msaa = (samples > 1).then(|| reflect_texture("phase 4 target (multisampled)", color_format, samples));
        let reflect_depth = reflect_texture("phase 4 depth", DEPTH_FORMAT, samples);
        let reflect_buffer = frame_buffer("phase 4 camera");
        let reflect = ReflectTarget { group: frame_group("phase 4 camera", &reflect_buffer, &white, &white), buffer: reflect_buffer, view: reflect_view, msaa: reflect_msaa, depth: reflect_depth };
        let env_buffer = frame_buffer("envmap camera");
        let env_group = frame_group("envmap camera", &env_buffer, &white, &white);
        // The specular copy reads the map as its base texture (group 1).
        let specular_source = {
            let params = MaterialParams { base_color: [1.0; 4], tint: [1.0; 4], scale: [1.0; 2], kind: 0, flags: 1, alpha_ref: 0.0, mask_alpha: 0.0, uv_scroll: [0.0; 2], _pad: [0.0; 4], texgen: [0.0; 4] };
            let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("__specular__ source"), contents: bytemuck::bytes_of(&params), usage: wgpu::BufferUsages::UNIFORM });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("__specular__ source"),
                layout: &material_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&env_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&white) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&env_sampler) },
                ],
            })
        };
        // The map's own draws (FUN_00562F68): one sample; `depth`: (compare, write), None for a pass without depth.
        let make_env = |label: &str, vs: &str, fs: &str, blend: Option<wgpu::BlendState>, write_mask: wgpu::ColorWrites, buffers: &[Option<wgpu::VertexBufferLayout<'_>>], depth: Option<(wgpu::CompareFunction, bool)>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: Default::default(),
                depth_stencil: depth.map(|(compare, write)| wgpu::DepthStencilState {
                    format: envmap::DEPTH_FORMAT,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: ENV_FORMAT, blend, write_mask })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let model_buffers = [
            Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<GpuVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &VERTEX_ATTRS }),
            Some(wgpu::VertexBufferLayout { array_stride: INSTANCE_STRIDE, step_mode: wgpu::VertexStepMode::Instance, attributes: &INSTANCE_ATTRS }),
        ];
        let env = EnvTarget {
            texture: env_texture,
            view: env_view,
            // GU-126: 16-bit, as the game's `EnvMap Depth` (`envmap::DEPTH_FORMAT`).
            depth: reflect_texture("envmap depth", envmap::DEPTH_FORMAT, 1),
            // FUN_00563C58: ALPHA 0x0A (Cs) with ABE off, ATST ALWAYS, ZTST GEQUAL, z write, no fog or lighting; a
            // material's own states replace these. The alpha is what the intensity sprite leaves (`fs_env_*`): its TEST
            // 0x34003 has DATE 1 / DATM 0, so it skips the pixels whose As is 0x80 or more (GU-126).
            city: {
                let city = |label: &str, fs: &str, blend: Option<wgpu::BlendState>, write: bool, mask: wgpu::ColorWrites| make_env(label, "vs_main", fs, blend, mask, &model_buffers, Some((wgpu::CompareFunction::LessEqual, write)));
                let (all, rgb) = (wgpu::ColorWrites::ALL, wgpu::ColorWrites::COLOR);
                // (pass, pipelines, the same for a `colorwrite rgb` batch).
                let one = |pass: Pass, label: &str, fs: &str| (pass, vec![city(label, fs, None, true, all)], vec![city(label, fs, None, true, rgb)]);
                // Blended: the colour by As, then the alpha alone.
                let two = |pass: Pass, label: &str, fs: &str, alpha: &str| {
                    let color = || city(label, fs, Some(normal), true, rgb);
                    (pass, vec![color(), city(label, alpha, None, false, wgpu::ColorWrites::ALPHA)], vec![color()])
                };
                vec![
                    one(Pass::Decal, "envmap-decal", "fs_env_source"),
                    one(Pass::Overwrite, "envmap-overwrite", "fs_env_opaque"),
                    one(Pass::TemplateDecal, "envmap-template", "fs_env_template"),
                    two(Pass::TemplateDecalBlend, "envmap-template-blend", "fs_template_pass", "fs_env_template"),
                    (
                        Pass::TemplateCutoutDecal,
                        vec![city("envmap-cutout", "fs_env_cutout", None, true, all), city("envmap-cutout-fail", "fs_cutout_fail", None, false, rgb)],
                        vec![city("envmap-cutout", "fs_env_cutout", None, true, rgb), city("envmap-cutout-fail", "fs_cutout_fail", None, false, rgb)],
                    ),
                    two(Pass::Water, "envmap-water", "fs_water", "fs_env_source"),
                    // In the garage FUN_00563C58 also draws every placed garage prop in passes 2 and 0x20 (FUN_0038EC00
                    // → FUN_00396DA8, no states of their own): `ground` and unflagged props, under these states.
                    one(Pass::PropGround, "envmap-prop-ground", "fs_env_source"),
                    one(Pass::PropDefault, "envmap-prop", "fs_env_source"),
                    two(Pass::PropTemplate, "envmap-prop-template", "fs_template_pass", "fs_env_template"),
                ]
            },
            buffer: env_buffer,
            group: env_group,
            // The sky hat's second mesh: blend set 5 (overwrite, Cs) with ABE on and colour mask 0xF, so it writes its
            // colour and As (FUN_00562F68 → FUN_0025C1E8).
            sky: make_env("envmap-sky", "vs_env_sky", "fs_env_sky", None, wgpu::ColorWrites::ALL, &model_buffers, Some((wgpu::CompareFunction::LessEqual, false))),
            // The backdrop: blend set 1 (add, Cs·FIX / 0x80 + Cd), colour mask 7.
            backdrop_pipeline: make_env("envmap-backdrop", "vs_fullscreen", "fs_env_backdrop", Some(add_one), wgpu::ColorWrites::COLOR, &[], Some((wgpu::CompareFunction::Always, false))),
            backdrop: None,
            // FUN_005641E8: raw ALPHA 0x48 (FUN_0052ECB8(2): Cs·As + Cd), FBMSK 0 (FUN_0052EF40(1, 1)), ZTST ALWAYS
            // (FUN_0052EC98(1)) without z write (FUN_0052EE80(0)), ATE on (FUN_0052EBF0(1)) with GREATER 0x20 and AFAIL
            // RGB_ONLY. The GS writes As unblended into the alpha where the test passes, so the colour and the alpha are
            // two draws here.
            glow_pipelines: [
                make_env("envmap-glow", "vs_env_glow", "fs_env_glow", Some(additive), wgpu::ColorWrites::COLOR, &model_buffers, Some((wgpu::CompareFunction::Always, false))),
                make_env("envmap-glow-alpha", "vs_env_glow", "fs_env_glow_alpha", None, wgpu::ColorWrites::ALPHA, &model_buffers, Some((wgpu::CompareFunction::Always, false))),
            ],
            glow: None,
            specular: specular_view,
            // FUN_003B53A8: preset 0xE (overwrite), FBMSK(1, 1) (every channel written).
            specular_pipeline: make_env("envmap-specular", "vs_fullscreen", "fs_env_specular", None, wgpu::ColorWrites::ALL, &[], None),
            specular_source,
        };
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()),
        });
        let paint_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("paint"),
            source: wgpu::ShaderSource::Wgsl(include_str!("paint.wgsl").into()),
        });
        let paint_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("paint"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::FRAGMENT), texture_entry(1), texture_entry(2), texture_entry(3)],
        });
        let paint_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("paint"),
            bind_group_layouts: &[Some(&paint_layout)],
            immediate_size: 0,
        });
        let paint_target = Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let paint_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("paint"),
            layout: Some(&paint_pipeline_layout),
            vertex: wgpu::VertexState { module: &paint_shader, entry_point: Some("vs_paint"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &paint_shader,
                entry_point: Some("fs_paint"),
                compilation_options: Default::default(),
                targets: &[paint_target.clone(), paint_target],
            }),
            multiview_mask: None,
            cache: None,
        });
        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[
                texture_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
                texture_entry(4),
            ],
        });
        let post_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post"),
            bind_group_layouts: &[Some(&post_layout)],
            immediate_size: 0,
        });
        let post_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("post"),
            layout: Some(&post_pipeline_layout),
            vertex: wgpu::VertexState { module: &post_shader, entry_point: Some("vs_post"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_post"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let level_blend = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::Src, operation: wgpu::BlendOperation::Add };
        let level_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("display level"), bind_group_layouts: &[], immediate_size: 0 });
        let level_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("display level"),
            layout: Some(&level_layout),
            vertex: wgpu::VertexState { module: &post_shader, entry_point: Some("vs_level"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_level"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: Some(wgpu::BlendState { color: level_blend, alpha: wgpu::BlendComponent::REPLACE }), write_mask: wgpu::ColorWrites::COLOR })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let post_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let grab_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grab"),
            entries: &[
                texture_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                uniform_entry(3, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let grab_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("grab"),
            bind_group_layouts: &[Some(&grab_layout)],
            immediate_size: 0,
        });
        let [grab_pipeline, frame_copy_pipeline] = ["fs_grab", "fs_copy"].map(|entry| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: Some(&grab_pipeline_layout),
            vertex: wgpu::VertexState { module: &post_shader, entry_point: Some("vs_post"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        }));
        let glow = GlowPipelines::new(device, color_format, samples);
        let sun = SunPipelines::new(device, color_format, samples);
        let sos = sos::SosPipelines::new(device, color_format, samples);
        let cone = headlight::ConePipelines::new(device, color_format, samples);
        let trails = trails::TrailPipelines::new(device, color_format, samples);
        let enhance_pipelines = enhance::EnhancePipelines::new(device, queue, color_format, samples);
        Self {
            enhance: Default::default(),
            anisotropy: MAX_ANISOTROPY,
            enhance_pipelines,
            dlss: None,
            frame: std::cell::Cell::new(1),
            glow,
            sun,
            sos,
            sun_glow: None,
            trails,
            trail_draw: None,
            sos_movers: None,
            cone,
            cone_draw: None,
            pipelines, camera_buffer, camera_group, overlay_buffer, overlay_group, clear_buffer, clear_group, stealth_group, material_layout, sampler, ps2_mips: false, object_rigs: [[[0.0; 4]; 8]; OBJECT_RIGS], white, models: Vec::new(), color_format, samples,
            render_scale: 1.0, fixed_size: None, gpu_timer: None, drawn: std::cell::Cell::new(0), fxaa: false, post_pipeline, level_pipeline, display_level: display_level(None), paint: Vec::new(), paint_pipeline, paint_layout, post_layout, post_sampler, clamp_sampler: env_sampler, grab_pipeline, grab_layout, frame_copy_pipeline, frame_copy_layout, loose_layout, dynamic: Vec::new(), effects: Vec::new(), bolt_state: BoltState::default(), traffic: Vec::new(), debris: None, env,
            reflect,
        }
    }

    /// The car environment map as last drawn, `envmap::SIZE` square RGBA8 (the control channel's `envmap`, to compare
    /// with the PS2's `EnvMap` target).
    pub fn read_env_map(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Vec<u8>> {
        let row = envmap::SIZE * 4;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("envmap readback"),
            size: u64::from(row * envmap::SIZE),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.env.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(envmap::SIZE) } },
            wgpu::Extent3d { width: envmap::SIZE, height: envmap::SIZE, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely()).context("device poll")?;
        rx.recv()?.context("map readback")?;
        let data = slice.get_mapped_range().map_err(|e| anyhow::anyhow!("map range: {e:?}"))?;
        Ok(data.to_vec())
    }

    /// The car environment map's backdrop (FUN_00561540, manager +0x34: `fx_static_envmap_garage` in the garage, else
    /// `fx_static_envmap_night`), RGBA8 with PS2 alpha scaled to 255.
    pub fn set_env_backdrop(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, rgba: &[u8]) {
        let view = texture(device, queue, width, height, rgba).1;
        let params = MaterialParams { base_color: [1.0; 4], tint: [1.0; 4], scale: [1.0; 2], kind: 0, flags: 1, alpha_ref: 0.0, mask_alpha: 0.0, uv_scroll: [0.0; 2], _pad: [0.0; 4], texgen: [0.0; 4] };
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("envmap backdrop"), contents: bytemuck::bytes_of(&params), usage: wgpu::BufferUsages::UNIFORM });
        self.env.backdrop = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("envmap backdrop"),
            layout: &self.material_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.white) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        }));
    }

    /// The car environment map's glow texture (FUN_00561540, manager +0x30: `fx_envmap_glow`), RGBA8 with PS2 alpha
    /// scaled to 255; the glows are drawn once it is set.
    pub fn set_env_glow_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, rgba: &[u8]) {
        let view = texture(device, queue, width, height, rgba).1;
        let params = MaterialParams { base_color: [1.0; 4], tint: [1.0; 4], scale: [1.0; 2], kind: 0, flags: 1, alpha_ref: envmap::GLOW_ALPHA_REF, mask_alpha: 0.0, uv_scroll: [0.0; 2], _pad: [0.0; 4], texgen: [0.0; 4] };
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("envmap glow"), contents: bytemuck::bytes_of(&params), usage: wgpu::BufferUsages::UNIFORM });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("envmap glow"),
            layout: &self.material_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.white) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let identity = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("envmap glow instance"),
            contents: bytemuck::cast_slice(&instance_data(&Mat4::IDENTITY, [1.0; 4], None, 0, [1.0; FADE_VIEWS])),
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.env.glow = Some(EnvGlowLayer { group, identity, vertices: None, count: 0 });
    }

    /// The glows the next environment map draws (mcGlow's list +0x2CC, which FUN_005641E8 draws and FUN_00254130
    /// empties; only with one local player). Without the texture nothing is drawn.
    pub fn set_env_glows(&mut self, device: &wgpu::Device, glows: &[envmap::Glow], garage: bool) {
        let Some(layer) = &mut self.env.glow else { return };
        layer.count = 0;
        let tris = envmap::glow_triangles(glows, garage);
        if tris.is_empty() {
            return;
        }
        let vertices: Vec<GpuVertex> = tris
            .iter()
            .flat_map(|t| (0..3).map(move |k| GpuVertex { position: t.corners[k].to_array(), normal: [0.0, 1.0, 0.0], color: t.colors[k], uv0: t.uv[k], uv1: [0.0; 2], dent: [0.0; 4] }))
            .collect();
        layer.vertices = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("envmap glows"), contents: bytemuck::cast_slice(&vertices), usage: wgpu::BufferUsages::VERTEX }));
        layer.count = vertices.len() as u32;
    }

    /// Removes every dynamic layer (e.g. on a city switch).
    pub fn clear_dynamic_layers(&mut self) {
        self.dynamic.clear();
        self.effects.clear();
        self.debris = None;
    }

    /// The view draw's effects after the pickups (0x511D68), drawn in this order: the holders' draws FUN_002DBD90
    /// (0x511DC0 for the session players, 0x511E24 for the AI racers: a shot's bolts, then the effect's draw, the
    /// Shield's bubble and its rings or Ice's cube), then the Disruptor's overlay (0x511EC0: its quads, its own view
    /// copy and the sphere). A listed layer is drawn only here; a listed [`DistortSite::Effect`] model takes its own
    /// copy of the frame so far.
    pub fn set_effects(&mut self, effects: Vec<Effect>, state: BoltState) {
        self.bolt_state = state;
        self.effects = effects;
    }

    pub fn set_debris(&mut self, id: Option<DynLayerId>) {
        self.debris = id;
    }

    pub fn set_traffic_model(&mut self, id: ModelId, nodes: usize) {
        let m = &mut self.models[id.0];
        m.pass_0x20 = Some(5);
        m.traffic_copies = traffic_copies(&m.order, nodes,
            m.ordered.iter().map(|&b| (b, m.batches[b].instances.clone())));
    }

    pub fn set_traffic_order(&mut self, draws: Vec<(u64, ModelId, usize)>) {
        self.traffic = traffic_order(draws);
    }

    /// Adds a dynamic-quad layer with its texture (RGBA8); `alpha_ref` is the alpha-test reference (0..1, PS2
    /// 0x80 = 1) for [`DynKind::AlphaTest`].
    pub fn add_dynamic_layer(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, kind: DynKind, alpha_ref: f32, width: u32, height: u32, rgba: &[u8]) -> DynLayerId {
        let view = texture(device, queue, width, height, rgba).1;
        let params = MaterialParams { base_color: [1.0; 4], tint: [1.0; 4], scale: [1.0; 2], kind: 0, flags: 1, alpha_ref, mask_alpha: 0.0, uv_scroll: [0.0; 2], _pad: [0.0; 4], texgen: [0.0; 4] };
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("dynamic-material"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let group = self.dynamic_group(device, &buffer, &view);
        let identity = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("dynamic-instance"),
            contents: bytemuck::cast_slice(&instance_data(&Mat4::IDENTITY, [1.0; 4], None, 0, [1.0; FADE_VIEWS])),
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.dynamic.push(DynLayer { kind, group, params: buffer, texture: view, identity, vertices: None, indices: None, index_count: 0, after_glow: false, after_sun: false, loose: false, reflection: false, view: None });
        DynLayerId(self.dynamic.len() - 1)
    }

    fn dynamic_group(&self, device: &wgpu::Device, params: &wgpu::Buffer, texture: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("dynamic"),
            layout: &self.material_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(texture) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.white) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    /// Texture filtering at a grazing angle, up to `level` samples. Call before uploading models (their bind groups
    /// take the sampler), and before `use_ps2_filtering`, which has none.
    pub fn use_anisotropy(&mut self, device: &wgpu::Device, level: u16) {
        self.anisotropy = level.clamp(1, MAX_ANISOTROPY);
        self.sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: self.anisotropy,
            ..Default::default()
        });
    }

    /// PC-only (PC-08): draws through DLSS from the next targets on (`create_targets`), or not. It needs a renderer
    /// without MSAA.
    pub fn use_dlss(&mut self, device: &wgpu::Device, dlss: Option<(&mc3_dlss::Sdk, mc3_dlss::Mode)>) {
        self.dlss = dlss.map(|(sdk, mode)| Dlss { sdk: sdk.clone(), mode, motion: motion::MotionPipelines::new(device) });
    }

    /// Changes the MSAA sample count and the texture filtering (the PS2 look's, or the anisotropy) of a renderer in use (PC options, U-09): the
    /// pipelines are made again. The dynamic layers and the sun's texture keep their ids. The models stay while the
    /// filtering does; a change of it needs their textures uploaded again, so they are dropped and true is returned:
    /// the caller adds them anew. The render targets have to be created again either way (`create_targets`).
    pub fn reconfigure(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, samples: u32, ps2_look: bool, anisotropy: u16) -> bool {
        let mut new = Renderer::new(device, queue, self.color_format, samples);
        new.use_anisotropy(device, anisotropy);
        if ps2_look {
            new.use_ps2_filtering(device);
        }
        let old = std::mem::replace(self, new);
        self.render_scale = old.render_scale;
        self.fixed_size = old.fixed_size;
        self.fxaa = old.fxaa;
        self.enhance = old.enhance;
        self.dlss = old.dlss;
        self.frame = old.frame;
        self.gpu_timer = old.gpu_timer;
        self.display_level = old.display_level;
        self.object_rigs = old.object_rigs;
        self.debris = old.debris;
        self.dynamic = old.dynamic;
        for i in 0..self.dynamic.len() {
            self.dynamic[i].group = self.dynamic_group(device, &self.dynamic[i].params, &self.dynamic[i].texture);
        }
        self.sun_glow = old.sun_glow.map(|(_, view)| (self.sun_group(device, &view), view));
        if ps2_look != old.ps2_mips || self.anisotropy != old.anisotropy {
            return true;
        }
        self.models = old.models;
        self.traffic = old.traffic;
        false
    }

    /// Draws a layer after the frame-buffer glow (the view draw's calls after FUN_001CD4B0, 0x511C18: the glow lists,
    /// the sparks, the particle fog, the race's vt+0xA8 draw), whether or not the glow runs; the others are drawn
    /// before it, after the models.
    pub fn set_after_glow(&mut self, layer: DynLayerId, on: bool) {
        if let Some(l) = self.dynamic.get_mut(layer.0) {
            l.after_glow = on;
        }
    }

    /// PC-only (PC-08): a layer of fast, see-through things after the frame-buffer glow (rain, smoke). They have no motion
    /// of their own for DLSS, which would smear or lose them, so with it they are drawn past the upscale, at the
    /// output's size and behind the scene's depth. Without DLSS this changes nothing.
    pub fn set_loose(&mut self, layer: DynLayerId, on: bool) {
        if let Some(l) = self.dynamic.get_mut(layer.0) {
            l.loose = on;
        }
    }

    /// Draws a layer in split-screen view `view` only (None: in every view).
    pub fn set_layer_view(&mut self, layer: DynLayerId, view: Option<usize>) {
        if let Some(l) = self.dynamic.get_mut(layer.0) {
            l.view = view;
        }
    }

    /// Draws a layer after the sun (the view draw's calls after FUN_0024FFB0 at 0x511D48: the race's vt+0xA8 draw, the
    /// pickups); such a layer is also drawn after the frame-buffer glow.
    pub fn set_after_sun(&mut self, layer: DynLayerId, on: bool) {
        if let Some(l) = self.dynamic.get_mut(layer.0) {
            l.after_sun = on;
            l.after_glow |= on;
        }
    }

    /// Draws a layer as the road reflection list (mcGlow +0x129C0): FUN_00253F48 draws it at the end of the scene
    /// loop's phase 4, into the phase's target (glow.md "Phase 4"), so it reaches the frame through the colour sprite;
    /// not drawn where phase 4 is not (more than one local player).
    pub fn set_reflection(&mut self, layer: DynLayerId, on: bool) {
        if let Some(l) = self.dynamic.get_mut(layer.0) {
            l.reflection = on;
        }
    }

    /// The player's headlight cone for the next frames (`headlight`), drawn only with one view covering the frame.
    pub fn set_headlight_cone(&mut self, device: &wgpu::Device, cone: Option<&headlight::HeadlightCone>) {
        self.cone_draw = cone.and_then(|c| headlight::ConeDraw::new(device, c));
    }

    /// The traffic cars and trains FUN_001C9C78 draws into the sense of speed's source (`sos::Mover`), in order.
    pub fn set_sos_movers(&mut self, device: &wgpu::Device, movers: &[sos::Mover]) {
        let mut data: Vec<[f32; 17]> = Vec::new();
        let mut draws = Vec::new();
        for mv in movers {
            let Some(m) = self.models.get(mv.model.0) else { continue };
            let base = data.len();
            data.extend(mv.transforms.iter().map(|t| {
                let mut d = [mv.alpha as f32; 17];
                d[..16].copy_from_slice(&t.to_cols_array());
                d
            }));
            for b in &m.batches {
                let nodes = b.instances.clone().filter_map(|slot| m.order.get(slot as usize));
                draws.extend(nodes.filter(|&&i| mv.transforms.get(i).is_some_and(|t| *t != Mat4::ZERO)).map(|&i| (mv.model.0, b.primitive, (base + i) as u32)));
            }
        }
        self.sos_movers = (!draws.is_empty()).then(|| sos::MoverDraws {
            instances: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("sos movers"), contents: bytemuck::cast_slice(&data), usage: wgpu::BufferUsages::VERTEX }),
            draws,
        });
    }

    /// The light trails to draw with the next frames (`trails`, FUN_001D0420): only with one view covering the frame.
    pub fn set_trails(&mut self, draw: Option<trails::TrailDraw>) {
        self.trail_draw = draw;
    }

    /// The sun's texture (`fx_hlight_glow`, mcGlow +0x128), RGBA8; the sun is drawn only once it is set.
    pub fn set_sun_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, rgba: &[u8]) {
        let view = texture(device, queue, width, height, rgba).1;
        self.sun_glow = Some((self.sun_group(device, &view), view));
    }

    fn sun_group(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sun glow"),
            layout: &self.sun.glow_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    /// Replaces this frame's quads of a dynamic layer.
    /// Replaces a dynamic layer's contents with Gouraud-coloured triangles (fans and strips built by the caller).
    pub fn set_dynamic_triangles(&mut self, device: &wgpu::Device, layer: DynLayerId, tris: &[DynTri]) {
        let Some(layer) = self.dynamic.get_mut(layer.0) else { return };
        layer.index_count = 0;
        if tris.is_empty() {
            return;
        }
        let mut vertices = Vec::with_capacity(tris.len() * 3);
        for t in tris {
            for k in 0..3 {
                vertices.push(GpuVertex { position: t.corners[k].to_array(), normal: [0.0, 1.0, 0.0], color: t.colors[k], uv0: t.uv[k], uv1: [0.0; 2], dent: [0.0; 4] });
            }
        }
        let indices: Vec<u32> = (0..vertices.len() as u32).collect();
        layer.vertices = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("dynamic-vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        }));
        layer.indices = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("dynamic-indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        }));
        layer.index_count = indices.len() as u32;
    }

    pub fn set_dynamic_quads(&mut self, device: &wgpu::Device, layer: DynLayerId, quads: &[DynQuad]) {
        let Some(layer) = self.dynamic.get_mut(layer.0) else { return };
        layer.index_count = 0;
        if quads.is_empty() {
            return;
        }
        let mut vertices = Vec::with_capacity(quads.len() * 4);
        let mut indices = Vec::with_capacity(quads.len() * 6);
        for q in quads {
            let base = vertices.len() as u32;
            for k in 0..4 {
                vertices.push(GpuVertex { position: q.corners[k].to_array(), normal: [0.0, 1.0, 0.0], color: q.color, uv0: q.uv[k], uv1: [0.0; 2], dent: [0.0; 4] });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }
        layer.vertices = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("dynamic-vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        }));
        layer.indices = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("dynamic-indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        }));
        layer.index_count = indices.len() as u32;
    }

    /// Uploads a scene. Its instance transforms start as the scene's and can be replaced with [`Self::set_instances`].
    pub fn add_model(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) -> ModelId {
        let built = self.model_builder(device, queue).build(scene);
        self.add_built(built)
    }

    /// What it takes to upload a scene away from the renderer, e.g. on a loading thread while frames are drawn.
    pub fn model_builder(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> ModelBuilder {
        ModelBuilder {
            device: device.clone(),
            queue: queue.clone(),
            material_layout: self.material_layout.clone(),
            sampler: self.sampler.clone(),
            clamp_sampler: self.clamp_sampler.clone(),
            white: self.white.clone(),
            ps2_mips: self.ps2_mips,
        }
    }

    /// Adds a model [`ModelBuilder::build`] uploaded.
    pub fn add_built(&mut self, model: BuiltModel) -> ModelId {
        self.models.push(model.0);
        ModelId(self.models.len() - 1)
    }

    /// Marks `model` as a car whose instances take the frame's dent table `slot` (< `DENT_TABLES`; applied at the
    /// next `set_instances`), or none.
    pub fn set_model_dent(&mut self, model: ModelId, slot: Option<u8>) {
        self.models[model.0].dent = slot.filter(|&s| (s as usize) < DENT_TABLES);
    }

    /// Keeps the instances' places for the next frames' motion (DLSS only).
    fn track_instances(&self, m: &GpuModel, transforms: &[Mat4]) {
        if self.dlss.is_some() {
            m.track.borrow_mut().set(self.frame.get(), m.order.iter().map(|&i| transforms[i]).collect());
        }
    }

    /// Replaces a model's instance transforms (indexed like the scene's `instances`).
    pub fn set_instances(&self, queue: &wgpu::Queue, model: ModelId, transforms: &[Mat4]) {
        let m = &self.models[model.0];
        let data: Vec<[f32; 26]> = m.order.iter().enumerate().map(|(k, &i)| instance_data(&transforms[i], [1.0; 4], m.dent, 0, m.fade(k))).collect();
        if !data.is_empty() {
            queue.write_buffer(&m.instance_buffer, 0, bytemuck::cast_slice(&data));
        }
        self.track_instances(m, transforms);
        m.update_bounds(transforms);
    }

    /// Replaces a model's instance transforms and colour multipliers (indexed like the scene's `instances`).
    pub fn set_instances_colored(&self, queue: &wgpu::Queue, model: ModelId, transforms: &[Mat4], colors: &[[f32; 4]]) {
        let m = &self.models[model.0];
        let data: Vec<[f32; 26]> = m.order.iter().enumerate().map(|(k, &i)| instance_data(&transforms[i], colors[i], m.dent, 0, m.fade(k))).collect();
        if !data.is_empty() {
            queue.write_buffer(&m.instance_buffer, 0, bytemuck::cast_slice(&data));
        }
        self.track_instances(m, transforms);
        m.update_bounds(transforms);
    }

    /// Replaces a model's instance transforms and their light rigs (indexed like the scene's `instances`): 0 the
    /// frame's car rig, k > 0 the object rig k − 1 of `set_object_rigs` (an object drawn with its own rig, e.g. a
    /// train car, FUN_00213DD0).
    pub fn set_instances_rigged(&self, queue: &wgpu::Queue, model: ModelId, transforms: &[Mat4], rigs: &[u32]) {
        let m = &self.models[model.0];
        let data: Vec<[f32; 26]> = m.order.iter().enumerate().map(|(k, &i)| instance_data(&transforms[i], [1.0; 4], m.dent, rigs.get(i).copied().unwrap_or(0), m.fade(k))).collect();
        if !data.is_empty() {
            queue.write_buffer(&m.instance_buffer, 0, bytemuck::cast_slice(&data));
        }
        self.track_instances(m, transforms);
        m.update_bounds(transforms);
    }

    /// [`Self::set_instances_colored`] with each instance's light rig (`set_instances_rigged`'s indices).
    pub fn set_instances_colored_rigged(&self, queue: &wgpu::Queue, model: ModelId, transforms: &[Mat4], colors: &[[f32; 4]], rigs: &[u32]) {
        let m = &self.models[model.0];
        let data: Vec<[f32; 26]> = m.order.iter().enumerate().map(|(k, &i)| instance_data(&transforms[i], colors[i], m.dent, rigs.get(i).copied().unwrap_or(0), m.fade(k))).collect();
        if !data.is_empty() {
            queue.write_buffer(&m.instance_buffer, 0, bytemuck::cast_slice(&data));
        }
        self.track_instances(m, transforms);
        m.update_bounds(transforms);
    }

    /// The objects' own light rigs for the next frames (at most `OBJECT_RIGS`; the rest are dropped): instance rig
    /// index k > 0 (`set_instances_rigged`) takes `rigs[k − 1]`; None: no rig (unlit).
    pub fn set_object_rigs(&mut self, rigs: &[Option<RigTuple>]) {
        self.object_rigs = std::array::from_fn(|k| rig_rows(rigs.get(k).copied().flatten()));
    }

    /// Rewrites the vertices of primitive `primitive` of scene mesh `mesh` (same count as loaded; positions, normals,
    /// colours, UVs; no morph data), e.g. a skinned character's posed vertices (`mc3_assets::skin`). Call
    /// `set_instances` afterwards to refresh the culling bounds.
    pub fn update_vertices(&self, queue: &wgpu::Queue, model: ModelId, mesh: usize, primitive: usize, vertices: &[mc3_assets::Vertex]) {
        let m = &self.models[model.0];
        let Some(p) = m.mesh_primitives.get(mesh).and_then(|r| m.primitives.get(r.start + primitive).filter(|_| primitive < r.len())) else {
            return;
        };
        let data: Vec<GpuVertex> =
            vertices.iter().map(|v| GpuVertex { position: v.position, normal: v.normal, color: v.color, uv0: v.uv0, uv1: v.uv1, dent: [0.0; 4] }).collect();
        if !data.is_empty() {
            queue.write_buffer(&p.vertices, 0, bytemuck::cast_slice(&data));
            p.bounds.set(vertex_bounds(vertices));
            if let Some(e) = &p.edges {
                let corners = aa1_edge_vertices(&data, &e.indices);
                if !corners.is_empty() && corners.len() as u32 == e.count {
                    queue.write_buffer(&e.vertices, 0, bytemuck::cast_slice(&corners));
                }
            }
            if self.dlss.is_some() {
                p.track.borrow_mut().set(self.frame.get(), data);
            }
        }
    }

    /// Replaces a model's contents with another scene (e.g. switching city variant), keeping its id.
    pub fn replace_model(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, model: ModelId, scene: &Scene) {
        self.add_model(device, queue, scene);
        let built = self.models.pop().expect("model just added");
        self.models[model.0] = built;
    }

    /// Rewrites texture `index` of a model (same size as uploaded; its mip chain is rebuilt), e.g. the car's paint
    /// map as the reflected city lights move.
    pub fn update_texture(&self, queue: &wgpu::Queue, model: ModelId, index: usize, rgba: &[u8]) {
        let Some(t) = self.models.get(model.0).and_then(|m| m.textures.get(index)) else { return };
        let (w, h) = (t.width(), t.height());
        let (levels, data) = mip_chain(w, h, rgba);
        let (mut lw, mut lh, mut offset) = (w, h, 0usize);
        for level in 0..levels.min(t.mip_level_count()) {
            let size = (lw * lh * 4) as usize;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: t, mip_level: level, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &data[offset..offset + size],
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(lw * 4), rows_per_image: Some(lh) },
                wgpu::Extent3d { width: lw, height: lh, depth_or_array_layers: 1 },
            );
            offset += size;
            lw = (lw / 2).max(1);
            lh = (lh / 2).max(1);
        }
    }

    /// The PS2 look's texture sampling (R-23): every packed texture's TEX1 (texture object +0x88, FUN_002B7448 for
    /// run-time ones) has MMAG 1 (bilinear) and MMIN 4 (bilinear within the nearest mip level), and the GS has no
    /// anisotropic filtering. Call before uploading models (their bind groups take the sampler).
    pub fn use_ps2_filtering(&mut self, device: &wgpu::Device) {
        // TEX1 MXL = levels − 1: only the stored levels exist (the GS clamps the LOD at MXL).
        self.ps2_mips = true;
        self.sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
    }

    /// Sets which of `model`'s instances (indexed like the scene's `instances`) view `view` draws (R-06: the city's
    /// visibility lists, `mc3::cityvis`); None draws every instance.
    pub fn set_view_mask(&mut self, model: ModelId, view: usize, mask: Option<&[bool]>) {
        let m = &mut self.models[model.0];
        if m.masks.len() <= view {
            m.masks.resize(view + 1, None);
        }
        m.masks[view] = mask.map(|k| m.order.iter().map(|&i| k.get(i).copied().unwrap_or(true)).collect());
    }

    /// The order view `view` draws `model`'s objects in: a rank per scene instance, lower first (the city's visible
    /// lists and the collected props; instances of one rank draw in scene order, `u32::MAX` last in batch order).
    /// Each object draws all its materials before the next object, as the game does, which decides what blends over
    /// what within a pass. Call after `set_view_mask`: masked instances are left out. None: by batch.
    pub fn set_view_order(&mut self, model: ModelId, view: usize, ranks: Option<&[u32]>) {
        let m = &mut self.models[model.0];
        if m.orders.len() <= view {
            m.orders.resize(view + 1, None);
        }
        m.orders[view] = ranks.map(|ranks| {
            let mask = m.masks.get(view).and_then(|m| m.as_deref());
            let batches: Vec<_> = m.ordered.iter().map(|&b| (b, m.batches[b].instances.clone())).collect();
            object_order(&batches, |slot| {
                let i = m.order[slot as usize];
                mask.is_none_or(|k| k[slot as usize]).then(|| (ranks.get(i).copied().unwrap_or(u32::MAX), i as u32))
            })
        });
    }

    /// GU-125: the instances (indexed like the scene's) that draw their `Material::pre_body` materials at mem 42 alpha 0:
    /// the nodes of the first car the traffic draw draws (`mc3::traffic::pre_body_car`), whose pre-body brake block
    /// sees the begin's basecolor 0x00FFFFFF. None: none. Every view takes it (the port gates the traffic once a frame).
    pub fn set_pre_body(&mut self, model: ModelId, mask: Option<&[bool]>) {
        let m = &mut self.models[model.0];
        m.pre_body_slots = mask.map(|k| m.order.iter().map(|&i| k.get(i).copied().unwrap_or(false)).collect());
    }

    /// The instances (indexed like the scene's) the car environment map draws, FUN_00563C58's queue; None: none.
    pub fn set_env_mask(&mut self, model: ModelId, mask: Option<&[bool]>) {
        let m = &mut self.models[model.0];
        m.env_mask = mask.map(|k| m.order.iter().map(|&i| k.get(i).copied().unwrap_or(false)).collect());
    }

    /// The props' distance fade in view `view` (below `FADE_VIEWS`), indexed like the scene's `instances`: the alpha
    /// passes' base colour alpha of FUN_0038C520 / 0x80 (1 = full strength). `Pass::Prop` multiplies its alpha by it;
    /// `Pass::PropDefault` takes the game's inverted alpha, 1 − it. Other passes ignore it.
    pub fn set_view_fades(&mut self, queue: &wgpu::Queue, model: ModelId, view: usize, fades: &[f32]) {
        if view >= FADE_VIEWS {
            return;
        }
        let m = &mut self.models[model.0];
        m.fades.resize(m.order.len(), [1.0; FADE_VIEWS]);
        for (slot, &i) in m.order.iter().enumerate() {
            let f = fades.get(i).copied().unwrap_or(1.0);
            if m.fades[slot][view] != f {
                m.fades[slot][view] = f;
                let at = slot as u64 * INSTANCE_STRIDE + ((FADE_OFFSET + view) * 4) as u64;
                queue.write_buffer(&m.instance_buffer, at, bytemuck::bytes_of(&f));
            }
        }
    }

    /// Drops every model but `keep` (a load's new game replaces the old one's models; a kept city stays). Returns
    /// the kept model's new id.
    pub fn keep_only(&mut self, keep: Option<ModelId>) -> Option<ModelId> {
        let kept = keep.filter(|id| id.0 < self.models.len()).map(|id| self.models.swap_remove(id.0));
        self.models.clear();
        self.traffic.clear();
        kept.map(|m| {
            self.models.push(m);
            ModelId(0)
        })
    }

    pub fn model_count(&self) -> usize {
        self.models.len()
    }

    pub fn set_visible(&mut self, model: ModelId, visible: bool) {
        self.models[model.0].visible = visible;
    }

    /// Moves `model` to the overlay pass (drawn with `Frame::overlay_view_proj` over the finished scene).
    pub fn set_overlay(&mut self, model: ModelId, on: bool) {
        self.models[model.0].overlay = on;
    }

    /// Where `model` draws when neither the city's passes, the car renderer nor pass 0x20 place it (`Site`).
    pub fn set_site(&mut self, model: ModelId, site: Site) {
        self.models[model.0].site = site;
    }

    /// Draws `model` in the game's pass 0x20 at renderer slot `slot` (`GpuModel::pass_0x20`): lower slots first.
    pub fn set_pass_0x20(&mut self, model: ModelId, slot: Option<u8>) {
        self.models[model.0].pass_0x20 = slot;
    }

    /// The instances (indexed like the scene's) of a pass-0x20 model that draw in pass 0x10, before every pass-0x20
    /// model: the traffic's drop shadows. A batch goes by its first instance (a shadow node's mesh is its own).
    pub fn set_pass_0x10(&mut self, model: ModelId, shadows: &[bool]) {
        let m = &mut self.models[model.0];
        m.pass_0x10 = m.order.iter().map(|&i| shadows.get(i).copied().unwrap_or(false)).collect();
    }

    /// Draws `model` cloaked (Stealth, car +0x281): after the non-city models, the view is copied into a 256 × 256
    /// render texture and the model's batches sample it through `distort.shadert`'s coordinates.
    pub fn set_cloak(&mut self, model: ModelId, on: bool) {
        self.models[model.0].cloak = on.then_some(Distort::CLOAK);
    }

    /// Draws a rider (or its head) model as a cloaked bike's (`rider_stealth.shadert`, `rider::stealth`): every batch
    /// once, normal-blended with depth written, in the rider's place after its bike.
    pub fn set_rider_stealth(&mut self, model: ModelId, on: bool) {
        self.models[model.0].stealth = on;
    }

    /// Draws `model` through `distort.shadert` with `d` (the Shield's bubble), as the cloak; None draws it normally.
    pub fn set_distort(&mut self, model: ModelId, d: Option<Distort>) {
        self.models[model.0].cloak = d;
    }

    /// Renders all visible models into `color` (format = `color_format`) with the given depth view.
    /// Render targets for a `width` x `height` output.
    pub fn create_targets(&self, device: &wgpu::Device, width: u32, height: u32) -> Targets {
        let post = self.fxaa || (self.render_scale - 1.0).abs() > 1e-3 || self.fixed_size.is_some();
        let scale = if post { self.render_scale.clamp(0.25, 2.0) } else { 1.0 };
        // DLSS renders at its mode's size and takes the place of the render scale, FXAA and MSAA.
        let storage = self.color_format != wgpu::TextureFormat::Bgra8Unorm || device.features().contains(wgpu::Features::BGRA8UNORM_STORAGE);
        let output_size = (width.max(1), height.max(1));
        let upscale = self.dlss.as_ref().filter(|_| storage && self.fixed_size.is_none() && self.samples == 1).and_then(|d| Some((d, d.sdk.render_size(output_size, d.mode)?)));
        let fxaa = self.fxaa && upscale.is_none();
        let (width, height) = match self.fixed_size {
            _ if upscale.is_some() => upscale.as_ref().map_or(output_size, |u| u.1),
            Some((w, h)) => (w.max(1), h.max(1)),
            None => (((width.max(1) as f32) * scale).round().max(1.0) as u32, ((height.max(1) as f32) * scale).round().max(1.0) as u32),
        };
        let options = if self.ps2_mips { enhance::Enhance::default() } else { self.enhance };
        let depth = create_depth(device, width, height, self.samples);
        let dlss = upscale.map(|(d, _)| DlssTargets {
            motion: d.motion.targets(device, &depth, (width, height)),
            output: device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("DLSS output"),
                    size: wgpu::Extent3d { width: output_size.0, height: output_size.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.color_format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default()),
            overlay_depth: create_depth(device, output_size.0, output_size.1, 1),
            size: output_size,
            mode: d.mode,
            feature: Default::default(),
            cameras: Default::default(),
            follows: std::cell::Cell::new(false),
            count: std::cell::Cell::new(0),
            last: std::cell::Cell::new(None),
        });
        // The cloak's copy and the frame-buffer glow read the frame, so the scene target always exists.
        let enhance;
        let post_uniform;
        let scene = Some({
            let view = device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("scene colour"),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.color_format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default());
            // The post pass's source: the upscaled frame with DLSS.
            let (picture, picture_size) = dlss.as_ref().map_or((&view, (width, height)), |d| (&d.output, d.size));
            let uniform = PostUniform { texel: [1.0 / picture_size.0 as f32, 1.0 / picture_size.1 as f32], fxaa: fxaa as u32, ps2: self.ps2_mips as u32, level: 1.0, bloom: options.bloom_weight(), sharpen: options.sharpening, pad: 0.0 };
            enhance = self.enhance_pipelines.targets(device, &options, &view, &depth, (width, height), (picture, picture_size));
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("post"),
                contents: bytemuck::bytes_of(&uniform),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("post"),
                layout: &self.post_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(picture) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.post_sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(enhance.bloom().unwrap_or(&self.enhance_pipelines.black)) },
                ],
            });
            post_uniform = Some(buffer);
            (view, group)
        });
        let msaa = (self.samples > 1).then(|| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("msaa colour"),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: self.samples,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.color_format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        });
        let color = |label, w, h| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.color_format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        // FUN_002CD0E0: `__metalflake__` (DAT_00616220) is a 256 × 256 32-bit render texture.
        let texture = color("cloak", 256, 256);
        let resolve = msaa.as_ref().map(|_| color("cloak resolve", width, height));
        let source = resolve.as_ref().or(scene.as_ref().map(|(v, _)| v)).expect("the scene target exists without MSAA");
        let rect = device.create_buffer(&wgpu::BufferDescriptor { label: Some("grab rect"), size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let grab_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("grab"),
            layout: &self.grab_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(source) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.post_sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: rect.as_entire_binding() },
            ],
        });
        let late_grab_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("late grab"),
            layout: &self.grab_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&scene.as_ref().expect("the scene target").0) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.post_sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: rect.as_entire_binding() },
            ],
        });
        let copy = color("frame copy", width, height);
        let copy_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame copy"),
            layout: &self.frame_copy_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&copy) }],
        });
        let cloak = CloakTargets { texture, resolve, grab_group, late_grab_group, rect, frame_copy: (copy, copy_group) };
        let glow = self.glow.targets(device, &scene.as_ref().expect("the scene target").0, &self.reflect.view, (width, height));
        let sun = self.sun.targets(device, &scene.as_ref().expect("the scene target").0, (width, height));
        let scene_view = &scene.as_ref().expect("the scene target").0;
        let frames: Vec<&wgpu::TextureView> = std::iter::once(scene_view).chain(cloak.resolve.as_ref()).collect();
        let sos = self.sos.targets(device, &frames, &depth, (width, height));
        let trails = self.trails.targets(device, &depth, (width, height));
        let cone = self.cone.targets(device, (width, height));
        Targets { dlss, enhance, options, depth, msaa, scene, post_uniform, size: (width, height), cloak, glow, sun, sos, cone, trails }
    }

    /// The present's modulate over the finished picture, the interface included ([`display_level`]).
    pub fn apply_display_level(&self, device: &wgpu::Device, queue: &wgpu::Queue, output: &wgpu::TextureView) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("display level") });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("display level"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.level_pipeline);
        let level = u32::from(self.display_level);
        pass.draw(0..3, level..level + 1);
        drop(pass);
        queue.submit([encoder.finish()]);
    }

    pub fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, output: &wgpu::TextureView, targets: &Targets, frame: &Frame) {
        self.render_with(device, queue, output, targets, frame, |_, _, _| {});
    }

    /// `render`, calling `frame_layer(view, width, height)` with the scene target between the scene pass and the
    /// post pass (submitted in that order): the PS2 look draws the HUD into its 512 x 448 frame there, so the HUD goes
    /// through the present's 16-bit copy as on the PS2 (R-23). Not called without a post pass.
    pub fn render_with(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        output: &wgpu::TextureView,
        targets: &Targets,
        frame: &Frame,
        frame_layer: impl FnOnce(&wgpu::TextureView, u32, u32),
    ) {
        self.render_views(device, queue, output, targets, &[(*frame, None)], frame_layer);
    }

    /// `render_with` for several views, each in its own rectangle of the target (x, y, width, height as fractions
    /// of it; None = the whole target), drawn in order: the split-screen layouts (R-21, `split_viewport`). Each
    /// view's clear colour fills its rectangle; the rest of the target is black (GU-76).
    pub fn render_views(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        output: &wgpu::TextureView,
        targets: &Targets,
        views: &[(Frame, Option<[f32; 4]>)],
        frame_layer: impl FnOnce(&wgpu::TextureView, u32, u32),
    ) {
        let scene_out = targets.scene.as_ref().map_or(output, |(v, _)| v);
        let mut drawn = 0;
        if let Some(d) = &targets.dlss {
            d.begin(views);
        }
        for (i, (frame, rect)) in views.iter().enumerate() {
            let viewport = rect.map(|[x, y, w, h]| {
                let (tw, th) = (targets.size.0 as f32, targets.size.1 as f32);
                [x * tw, y * th, w * tw, h * th]
            });
            drawn += self.draw_view(device, queue, scene_out, targets, frame, viewport, i, i + 1 == views.len(), views.len() == 1);
        }
        self.drawn.set(drawn);
        if let Some(d) = &targets.dlss {
            self.upscale(device, queue, scene_out, targets, d, views);
        }
        self.frame.set(self.frame.get() + 1);
        if let Some(b) = &targets.post_uniform {
            queue.write_buffer(b, std::mem::offset_of!(PostUniform, level) as u64, bytemuck::bytes_of(&(f32::from(self.display_level) / 128.0)));
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("post") });
        if let Some((view, group)) = &targets.scene {
            frame_layer(view, targets.size.0, targets.size.1);
            self.enhance_pipelines.run_bloom(&mut encoder, &targets.enhance);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: self.gpu_timer.as_ref().map(|t| t.writes(2)),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.post_pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        if let Some(t) = &self.gpu_timer {
            t.post.set(targets.scene.is_some());
            t.resolve(&mut encoder);
        }
        queue.submit([encoder.finish()]);
    }

    /// One view's scene and overlay passes into `scene_out`, submitted; returns the batches drawn. View 0 clears the
    /// colour target, `last` lets the multisampled buffer be discarded after its resolve; `view` picks the models'
    /// draw masks.
    #[allow(clippy::too_many_arguments)]
    fn draw_view(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene_out: &wgpu::TextureView,
        targets: &Targets,
        frame: &Frame,
        viewport: Option<[f32; 4]>,
        view: usize,
        last: bool,
        single: bool,
    ) -> usize {
        let first = view == 0;
        // DLSS: the picture moves by a part of a pixel each frame, everything drawn into the scene with it.
        let steady = frame;
        let offset = targets.dlss.as_ref().map_or([0.0; 2], |d| {
            let [w, h] = viewport.map_or([targets.size.0 as f32, targets.size.1 as f32], |v| [v[2], v[3]]);
            let [x, y] = d.jitter(targets.size);
            [2.0 * x / w, -2.0 * y / h]
        });
        let jittered;
        let frame = if targets.dlss.is_some() {
            jittered = Frame { view_proj: motion::shifted(steady.view_proj, offset), sky_view_proj: motion::shifted(steady.sky_view_proj, offset), ..*steady };
            &jittered
        } else {
            steady
        };
        // The frame-buffer glow: one view covering the frame only.
        let glow = frame.fb_glow.filter(|g| single && viewport.is_none() && g.tap_count > 0);
        // The sun: one view covering the frame (0x511D48 is behind the same player-count test), with its texture.
        let sun = frame.sun.filter(|_| single && viewport.is_none()).zip(self.sun_glow.as_ref().map(|(group, _)| group));
        // The light trails: FUN_001D0420 at 0x511D08 is behind the same player-count test.
        let trail = self.trail_draw.as_ref().filter(|_| single && viewport.is_none());
        // The sense of speed: one view covering the frame (FUN_001DC108 returns with more than one local player).
        let sos_draw = frame.sense_of_speed.filter(|s| single && viewport.is_none() && s.draws());
        // The headlight cone (FUN_001D7690 drops its list with more than one local player).
        let cone_draw = self.cone_draw.as_ref().filter(|_| single && viewport.is_none());
        // Phase 4 (FUN_0024A810, bit 4) runs only with a network session or one local player, its renderers included
        // (the test at its top skips the whole phase); with the city manager's +0x1D0 (the car environment map's
        // manager, `env_map`) its draws go into the manager's 256 × 256 target and reach the frame through
        // FUN_00561F18's sprites (glow.md "Phase 4"), else straight into the frame.
        let phase4_runs = single;
        let phase4 = phase4_runs && viewport.is_none() && frame.env_map.is_some();
        let (color, resolve_target) = match &targets.msaa {
            Some(m) => (m, Some(scene_out)),
            None => (scene_out, None),
        };
        let depth = &targets.depth;
        let [w, h] = viewport.map_or([targets.size.0 as f32, targets.size.1 as f32], |v| [v[2], v[3]]);
        let bias = targets.dlss.as_ref().map_or(0.0, |d| (targets.size.0 as f32 / d.size.0 as f32).log2() - 1.0);
        let uniform = self.frame_uniform(frame, [w, h], view, single, offset, bias);
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        let overlay = frame.overlay_view_proj.filter(|_| targets.dlss.is_none()).filter(|_| self.models.iter().any(|m| m.visible && m.overlay));
        if let Some(vp) = overlay {
            // No fog; the overlay's own rig (or none): the overlay models are drawn as their materials say.
            let u = overlay_uniform(uniform, frame, vp);
            queue.write_buffer(&self.overlay_buffer, 0, bytemuck::bytes_of(&u));
        }
        // Split views: the game clears only each view's own rectangle with its clear colour (FUN_005116C0 →
        // FUN_0052A3F8) and never the whole frame (FUN_0052D708(0)), so a part no view covers (three players'
        // fourth quarter, GU-76) is never drawn: the first view clears the target black, each view then fills its
        // rectangle.
        let [cr, cg, cb] = if viewport.is_some() { [0.0; 3] } else { frame.clear_color };
        if viewport.is_some() {
            let [r, g, b] = frame.clear_color;
            let u = FrameUniform { color_filter: [r, g, b, 1.0], ..uniform };
            queue.write_buffer(&self.clear_buffer, 0, bytemuck::bytes_of(&u));
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        if let Some(env) = &frame.env_map {
            self.draw_env_map(queue, &mut encoder, &uniform, env);
        }
        for paint in self.paint.get(view).into_iter().flatten() {
            self.draw_paint(device, &mut encoder, paint, frame.env_map.is_some());
        }
        let p = &self.pipelines;
        // The game's pass order: 0x2 opaque, 0x4 additive, 0x8 decal, 0x40 blend (FUN_0024A810); non-city
        // models (default state) after the opaque pass.
        // Steps in the game's pass order: 0x2 opaque, 0x4 additive, 0x8 decal, 0x40 blend (FUN_0024A810); non-city
        // models (default state) after the opaque pass. A step is a group of passes drawn together: per model, its
        // batches of the group's passes in model order (mesh, then material: `GpuModel::ordered`), each with its
        // pass's pipelines (two for the GS's per-pixel pass / fail pairs), so a material's own state applies where
        // the game draws it among the slot's other meshes (R-08).
        fn one<'p>(pass: Pass, pipelines: &[&'p wgpu::RenderPipeline]) -> Vec<(Pass, Vec<&'p wgpu::RenderPipeline>)> {
            vec![(pass, pipelines.to_vec())]
        }
        let flag = |d: mc3_assets::FlagDepth| -> Vec<(Pass, Vec<&wgpu::RenderPipeline>)> { (0..4).map(|k| (Pass::Flag(d, k), vec![&p.flag[d as usize][k as usize]])).collect() };
        let models_group = || -> Vec<(Pass, Vec<&wgpu::RenderPipeline>)> {
            vec![
                (Pass::Default, vec![&p.blend_pass]),
                (Pass::TypeOpaque, vec![&p.opaque]),
                (Pass::TypeBlend, vec![&p.translucent]),
                (Pass::TypeBlendNoZ, vec![&p.card_pass]),
                (Pass::TypeBlendAlways, vec![&p.type_blend_always]),
                (Pass::TypeBlendAlwaysNoZ, vec![&p.type_blend_always_noz]),
                (Pass::TypeCutout, vec![&p.type_cutout]),
                (Pass::TypeCutoutDepth, vec![&p.type_cutout_culled, &p.type_cutout_depth]),
                (Pass::TypeSource, vec![&p.type_source]),
                (Pass::TypeBlendGequal, vec![&p.type_gequal_pass, &p.type_gequal_fail]),
            ]
        };
        // A placed non-city model's batches (`Site`): the models' passes, the opaque nodes' and the unfogged studs'.
        let site_group = || -> Vec<(Pass, Vec<&wgpu::RenderPipeline>)> {
            [models_group(), one(Pass::Opaque, &[&p.opaque]), one(Pass::BaseColor, &[&p.base_color]), one(Pass::Unfogged, &[&p.unfogged])].concat()
        };
        // Which models a step draws: the main models (city, props, the non-city models drawn after the opaque slot),
        // the pass-0x20 models (traffic, trains), the cars' batches of pass 0x100 / 0x400 (with their riders after each
        // body), or the models of a `Site`.
        #[derive(Clone, Copy, PartialEq)]
        enum Draws {
            Main,
            Pass0x10,
            Pass0x20,
            CarBody,
            CarGlass,
            /// `Site::Pass8(slot)`.
            Pass8(u8),
            AfterScene,
            Layers(u8),
        }
        type Group<'p> = Vec<(Pass, Vec<&'p wgpu::RenderPipeline>)>;
        fn main(groups: Group<'_>) -> (Draws, Group<'_>) {
            (Draws::Main, groups)
        }
        let steps: Vec<(Draws, Vec<(Pass, Vec<&wgpu::RenderPipeline>)>)> = vec![
            main(one(Pass::Sky, &[&p.sky])),
            // The city's opaque slot: class-2 template materials and city_window_cutout among the slot's meshes.
            main(vec![
                (Pass::Opaque, vec![&p.opaque]),
                (Pass::TemplateOpaque, vec![&p.template_blend_z]),
                (Pass::TemplateCutout, vec![&p.cutout_pass, &p.cutout_fail]),
                // Pass 2's prop slot (slot 4): the `ground` props (the garages' floors).
                (Pass::PropGround, vec![&p.prop_pass]),
            ]),
            main(one(Pass::BaseColor, &[&p.base_color])),
            // City water: drawn in the opaque slot with its own blended passes.
            main(one(Pass::Water, &[&p.water_alpha, &p.water])),
            // The non-city models' materials: the default pass and the `.type` materials by their resolved states
            // (mc3_assets::gs), in model order.
            main(models_group()),
            // Flare cards whose prop type is `reflect` / `ground` (passes 4 / 2, FUN_00396DA8).
            main(one(Pass::CardReflect, &[&p.card_pass])),
            // The additive slot (0x4, mesh slot +0x1C: the reflected objects, drawn into phase 4's target).
            main(vec![
                (Pass::Additive, vec![&p.additive]),
                (Pass::AdditiveCulled, vec![&p.additive_culled]),
                (Pass::TemplateAdditive, vec![&p.template_blend_noz]),
                // Pass 4's prop slot (slot 4): the `reflect` props (the garages' mirrored rooms).
                (Pass::PropReflect, vec![&p.prop_pass]),
            ]),
            // Pass 0x8, slot 1: the road reflector studs (FUN_001DA940, mask 8; draw FUN_001DBD08), before the city's.
            (Draws::Pass8(1), site_group()),
            // Pass 0x8 (mesh slots +0x14, then +0x20, per object: FUN_00256FB8 / FUN_0024C330).
            main(vec![
                (Pass::Decal, vec![&p.decal]),
                (Pass::Overwrite, vec![&p.overwrite]),
                (Pass::TemplateDecal, vec![&p.template_test_z]),
                (Pass::TemplateDecalBlend, vec![&p.template_blend_z]),
                (Pass::TemplateCutoutDecal, vec![&p.cutout_decal_pass, &p.cutout_decal_fail]),
            ]),
            // Pass 0x8, slot 8: the pedestrians (the peds pack's renderer, mask 8), after the city's slots 2 and 3.
            (Draws::Pass8(8), site_group()),
            (Draws::Layers(DEBRIS_STAGE), Vec::new()), // pass 8 slot 11, FUN_001CE108
            // Pass 0x10: the traffic's drop shadows (FUN_0022AEC8), before every body of pass 0x20.
            (Draws::Pass0x10, models_group()),
            // Pass 0x20 (FUN_0024A810's slot order): slot 4 the props without lod flags, slot 5 the traffic, slot 6
            // the trains. The traffic's `ambient_body` / opaque nodes (Pass::BaseColor / Pass::Opaque) draw here too,
            // among the model's other materials (the main steps skip pass-0x20 models).
            main(vec![(Pass::PropDefault, vec![&p.prop_default]), (Pass::PropTemplate, vec![&p.template_blend_z]), (Pass::Card, vec![&p.card_pass])]),
            (Draws::Pass0x20, [models_group(), one(Pass::Opaque, &[&p.opaque]), one(Pass::BaseColor, &[&p.base_color]), one(Pass::Train, &[&p.train_pass])].concat()),
            // Pass 0x40: the city's blend slot (slots 2, 3), then the props with `alpha` (slot 4, FUN_00396DA8).
            main(vec![
                (Pass::Blend, vec![&p.city_blend_pass, &p.city_blend_fail]),
                (Pass::TemplateBlend, vec![&p.template_blend_z, &p.template_fail]),
                (Pass::TemplateCutoutBlend, vec![&p.cutout_pass, &p.cutout_fail]),
            ]),
            main(vec![(Pass::Prop, vec![&p.prop_pass]), (Pass::PropTemplateAlpha, vec![&p.template_blend_z]), (Pass::CardAlpha, vec![&p.card_pass])]),
            main(one(Pass::Translucent, &[&p.translucent])),
            // The car renderer (slot 10): pass 0x100 the wheels and body sweeps 0..4 (FUN_00304278), pass 0x400 the
            // glass sweeps 5 / 6 (FUN_003033E8), car by car in each.
            // The riders draw in the body's step with their own passes: the opaque one, which no car body uses.
            (Draws::CarBody, site_group()),
            (Draws::CarGlass, models_group()),
            // After the scene loop (FUN_005116C0): the body chunks (FUN_001BF960, 0x511BB8).
            (Draws::AfterScene, site_group()),
            (Draws::Layers(0), Vec::new()), // before race vt+0x118 (0x511BF4)
            // The race's marker draw (FUN_003CB6E8), after the scene loop.
            main(vec![
                (Pass::MarkerFlare, vec![&p.marker_flare]),
                (Pass::MarkerAdd, vec![&p.marker_add]),
                (Pass::MarkerStripe, vec![&p.marker_stripe]),
            ]),
            main(flag(mc3_assets::FlagDepth::Column)),
            // The race's draw after the city (FUN_003DB608): the world icons (slot +0x11C).
            main(one(Pass::Icon, &[&p.icon])),
            main(one(Pass::IconAlways, &[&p.icon_always])),
            main(flag(mc3_assets::FlagDepth::Icon)),
            main(flag(mc3_assets::FlagDepth::IconAlways)),
        ];
        // Phase 4's step (the additive slot) leaves the frame's steps when it is drawn into the target or not at all.
        let mut steps = steps;
        let additive_at = steps.iter().position(|s| s.1.iter().any(|g| g.0 == Pass::Additive));
        let additive_step = additive_at.filter(|_| phase4 || !phase4_runs).map(|i| steps.remove(i));
        // After the frame-buffer glow (0x511C18): the race's draw (vt+0xA8 at 0x511D68): the pickups' model.
        let post_steps: Vec<(Draws, Vec<(Pass, Vec<&wgpu::RenderPipeline>)>)> = vec![main(one(Pass::Unfogged, &[&p.unfogged]))];
        // Stealth's cloak: a cloaked car copies the view so far in its pass-0x100 draw (FUN_002FD818's FUN_0052AFB0
        // sprite into `__metalflake__`), so the scene pass ends after the cars' body step and resumes after the copy.
        let cloaked = self.models.iter().any(|m| m.visible && !m.overlay && m.cloak.is_some_and(|d| d.site == DistortSite::Cloak));
        // The effects' own copies (`set_effects`): a listed effect model that draws.
        let effect_model = |e: &Effect| match *e {
            Effect::Distort(id) => self.models.get(id.0).filter(|m| m.visible && !m.overlay && m.cloak.is_some_and(|d| d.site == DistortSite::Effect)),
            Effect::Layer(_) => None,
        };
        let wrap_layer = |e: &Effect| match *e {
            Effect::Layer(id) => self.dynamic.get(id.0).filter(|l| l.kind == DynKind::AdditiveWrap && 0 < l.index_count && l.view.is_none_or(|v| v == view)),
            Effect::Distort(_) => None,
        };
        // How often the effects copy the frame (a wrapping layer once a quad).
        let copies: u32 = self.effects.iter().map(|e| wrap_layer(e).map_or(effect_model(e).is_some() as u32, |l| l.index_count / 6)).sum();
        let late_copy = 0 < copies;
        let split = if cloaked { steps.iter().position(|s| s.0 == Draws::CarBody).map_or(steps.len(), |i| i + 1) } else { steps.len() };
        // Phase 4 starts with FUN_00562318 binding the target and ends with FUN_00561F18's sprites over the frame,
        // drawn where the additive slot's step was.
        let phase4_at = additive_at.unwrap_or(split).min(split);
        // Pass 0x80 (slots 12 and 14, before the car renderer's pass 0x100): where the colour filter and the sense of
        // speed draw.
        let pass_0x80 = steps.iter().position(|s| s.0 == Draws::CarBody);
        // Frustum culling (R-06): a batch whose instances' world box is outside the view is skipped. The sky hat
        // is drawn with its own matrix and never culled.
        let planes = frustum_planes(&frame.view_proj);
        let mut drawn = 0;
        // Stage 0: before the frame-buffer glow; 1: after it, before the sun; 2: after the sun; 3: phase 4's target.
        let draw_layer = |pass: &mut wgpu::RenderPass<'_>, layer: &DynLayer, fog: bool| {
            {
                let (Some(v), Some(i)) = (&layer.vertices, &layer.indices) else { return };
                if layer.index_count == 0 {
                    return;
                }
                pass.set_bind_group(1, &layer.group, &[]);
                pass.set_vertex_buffer(0, v.slice(..));
                pass.set_vertex_buffer(1, layer.identity.slice(..));
                pass.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32);
                match layer.kind {
                    DynKind::AlphaTest => {
                        pass.set_pipeline(&p.dynamic);
                        pass.draw_indexed(0..layer.index_count, 0, 0..1);
                        pass.set_pipeline(&p.dynamic_fail);
                        pass.draw_indexed(0..layer.index_count, 0, 0..1);
                    }
                    DynKind::Blend | DynKind::BlendUnfogged => {
                        pass.set_pipeline(if layer.kind == DynKind::Blend { &p.sprite_blend } else { &p.sprite_unfogged });
                        pass.draw_indexed(0..layer.index_count, 0, 0..1);
                    }
                    DynKind::Additive => {
                        pass.set_pipeline(if fog { &p.sprite_additive } else { &p.icon });
                        pass.draw_indexed(0..layer.index_count, 0, 0..1);
                    }
                    DynKind::AdditiveUnfogged => {
                        pass.set_pipeline(&p.icon);
                        pass.draw_indexed(0..layer.index_count, 0, 0..1);
                    }
                    // Reads the frame: the effect list draws it.
                    DynKind::AdditiveWrap => {}
                    DynKind::WindowPane | DynKind::WindowShard => {
                        pass.set_pipeline(if layer.kind == DynKind::WindowPane { &p.window_pass } else { &p.shard_pass });
                        pass.draw_indexed(0..layer.index_count, 0, 0..1);
                        pass.set_pipeline(&p.window_fail);
                        pass.draw_indexed(0..layer.index_count, 0, 0..1);
                    }
                    DynKind::WindowSheen => {
                        pass.set_pipeline(&p.window_sheen);
                        pass.draw_indexed(0..layer.index_count, 0, 0..1);
                    }
                }
            }
        };
        let draw_layers = |pass: &mut wgpu::RenderPass<'_>, stage: u8| {
            for (k, layer) in self.dynamic.iter().enumerate() {
                let site = layer_stage(DynLayerId(k), self.debris, layer.stage());
                if site == stage && !(layer.loose && targets.dlss.is_some()) && layer.view.is_none_or(|v| v == view) && !self.effects.contains(&Effect::Layer(DynLayerId(k))) {
                    draw_layer(pass, layer, true);
                }
            }
        };
        let draw_steps = |pass: &mut wgpu::RenderPass<'_>, steps: &[(Draws, Vec<(Pass, Vec<&wgpu::RenderPipeline>)>)], drawn: &mut usize| {
            let mut current: Option<*const wgpu::RenderPipeline> = None;
            for (draws, group) in steps {
                if let Draws::Layers(stage) = draws {
                    draw_layers(pass, *stage);
                    current = None; // a dynamic layer binds its own pipeline
                    continue;
                }
                let shown = |m: &&GpuModel| m.visible && !m.overlay && m.cloak.is_none();
                let mut models: Vec<(usize, &GpuModel)> = self
                    .models
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| shown(m))
                    .filter(|(_, m)| match draws {
                        Draws::Main => m.pass_0x20.is_none() && !m.car && m.site == Site::Main,
                        Draws::Pass0x10 | Draws::Pass0x20 => m.pass_0x20.is_some(),
                        Draws::CarBody | Draws::CarGlass => m.car && m.site == Site::Main,
                        Draws::Pass8(slot) => m.site == Site::Pass8(*slot),
                        Draws::AfterScene => m.site == Site::AfterScene,
                        Draws::Layers(_) => unreachable!(),
                    })
                    .collect();
                models.sort_by_key(|(_, m)| m.pass_0x20);
                // The pass-0x100 step: each car's riders right after it (`rider_order`).
                let riders: Vec<(usize, ModelId)> = if *draws == Draws::CarBody {
                    self.models.iter().enumerate().filter(|(_, m)| shown(m)).filter_map(|(i, m)| match m.site {
                        Site::Rider(owner) => Some((i, owner)),
                        _ => None,
                    }).collect()
                } else {
                    Vec::new()
                };
                let cars: Vec<usize> = models.iter().map(|&(i, _)| i).collect();
                let mut sequence = Vec::new();
                let mut traffic_pending = true;
                for (i, rider) in rider_order(&cars, &riders) {
                    let m = &self.models[i];
                    if m.pass_0x20 != Some(5) {
                        sequence.push((m, rider, None));
                    } else if traffic_pending {
                        traffic_pending = false;
                        for &(id, copy) in &self.traffic {
                            let car = &self.models[id.0];
                            if shown(&car) && let Some(runs) = car.traffic_copies.get(copy) {
                                sequence.push((car, false, Some(runs)));
                            }
                        }
                    }
                }
                for (model, rider, copy) in sequence {
                    // R-06: the view's draw mask (the city's visibility lists).
                    let mask = model.masks.get(view).and_then(|m| m.as_deref());
                    let on = |slot: u32| mask.is_none_or(|m| m[slot as usize]);
                    let mut bound = false;
                    let by_batch: Vec<(usize, std::ops::Range<u32>)>;
                    let items = match copy.or_else(|| model.orders.get(view).and_then(Option::as_ref)) {
                        Some(o) => o,
                        _ => {
                            by_batch = model.ordered.iter().map(|&b| (b, model.batches[b].instances.clone())).collect();
                            &by_batch
                        }
                    };
                    for (bi, slots) in items {
                        let batch = &model.batches[*bi];
                        // A cloaked bike's rider: the override draws each batch once, whatever its own pass.
                        if rider && model.stealth {
                            if *draws != Draws::CarBody || !box_in_frustum(&planes, batch.bounds.get()) {
                                continue;
                            }
                            if !bound {
                                pass.set_vertex_buffer(1, model.instance_buffer.slice(..));
                                bound = true;
                            }
                            let prim = &model.primitives[batch.primitive];
                            pass.set_vertex_buffer(0, prim.vertices.slice(..));
                            pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                            *drawn += 1;
                            if current != Some(&p.translucent as *const _) {
                                pass.set_pipeline(&p.translucent);
                                current = Some(&p.translucent as *const _);
                            }
                            pass.set_bind_group(1, &self.stealth_group, &[]);
                            pass.draw_indexed(0..prim.index_count, 0, slots.clone());
                            continue;
                        }
                        if !rider && matches!(draws, Draws::CarBody | Draws::CarGlass) && glass_sweep(batch.sweep) != (*draws == Draws::CarGlass) {
                            continue;
                        }
                        if matches!(draws, Draws::Pass0x10 | Draws::Pass0x20) && model.pass_0x10.get(batch.instances.start as usize).copied().unwrap_or(false) != (*draws == Draws::Pass0x10) {
                            continue;
                        }
                        let Some((step, pipelines)) = group.iter().find(|g| g.0 == batch.pass) else { continue };
                        if *step != Pass::Sky && !box_in_frustum(&planes, batch.bounds.get()) {
                            continue;
                        }
                        if mask.is_some() && !slots.clone().any(on) {
                            continue;
                        }
                        if !bound {
                            pass.set_vertex_buffer(1, model.instance_buffer.slice(..));
                            bound = true;
                        }
                        let prim = &model.primitives[batch.primitive];
                        pass.set_vertex_buffer(0, prim.vertices.slice(..));
                        pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                        let thumb = model.thumb(prim.material, frame.time);
                        // GU-125: the window car's slots of a pre-body material draw with its alpha-0 groups.
                        let pre_body = model.pre_body_groups.get(prim.material).and_then(|g| g.as_ref()).zip(model.pre_body_slots.as_deref())
                            .filter(|(_, k)| slots.clone().any(|s| k[s as usize]));
                        // GU-182: the parked car's templates set their own tests: GEQUAL 16 with `failalpha rgbaonly`, or
                        // ALWAYS, both with the normal blend.
                        let (tested, always) = ([&p.type_gequal_pass, &p.type_gequal_fail], [&p.type_blend_always]);
                        let pipelines: &[&wgpu::RenderPipeline] = match prim.garage_car {
                            Some(0) => &tested,
                            Some(_) => &always,
                            None => pipelines,
                        };
                        let resolved = pipelines.iter().map(|&pipeline| {
                            // The garage templates override the prop begin with ALWAYS and Cs.
                            if prim.garage_lightmap { return &p.opaque; }
                            let pipeline = if batch.cull { p.culled(pipeline) } else { pipeline };
                            if batch.rgb_only { p.rgb_only(pipeline) } else { pipeline }
                        });
                        // GU-128: the GS's per-pass destination alpha after a folded material's colour.
                        let alpha = if batch.pass == Pass::Train {
                            Some(&p.train_alpha)
                        } else {
                            batch.frame_alpha.then(|| &p.frame_alpha[batch.cull as usize])
                        };
                        // GU-126 / GU-127: keep the edge stream aligned with the index buffer.
                        let edge = prim.edges.as_ref().filter(|e| batch.aa1 && e.count == prim.index_count).map(|e| (&p.aa1_edge[(batch.pass == Pass::TypeSource) as usize][batch.cull as usize], Some(e)));
                        for (slots, indices) in triangle_runs(slots.clone(), prim.index_count, edge.is_some()) {
                            if mask.is_some() && !slots.clone().any(on) { continue; }
                            for (pipeline, edge) in resolved.clone().chain(alpha).map(|p| (p, None)).chain(edge) {
                                *drawn += 1;
                                if current != Some(pipeline as *const _) {
                                    pass.set_pipeline(pipeline);
                                    current = Some(pipeline as *const _);
                                }
                                if let Some(e) = edge {
                                    pass.set_vertex_buffer(0, e.vertices.slice(..));
                                } else if batch.aa1 {
                                    pass.set_vertex_buffer(0, prim.vertices.slice(..));
                                }
                                let draw = |pass: &mut wgpu::RenderPass<'_>, range: std::ops::Range<u32>| match edge {
                                    Some(_) => pass.draw(indices.clone(), range),
                                    None => pass.draw_indexed(indices.clone(), 0, range),
                                };
                                if thumb.is_none() && mask.is_none() && pre_body.is_none() {
                                    pass.set_bind_group(1, model.group(prim.material, frame.time), &[]);
                                    draw(pass, slots.clone());
                                    continue;
                                }
                                // GU-111: per object, the draw level from its sphere picks each texture's thumbnail; runs
                                // of drawn instances in the same state share a draw.
                                // Bits 0 / 1: the base / layer thumbnail; bit 2: the pre-body window (GU-125).
                                let state = |slot: u32| {
                                    let window = (pre_body.is_some_and(|(_, k)| k[slot as usize]) as usize) << 2;
                                    let Some(thumb) = thumb else { return window };
                                    let level = model.spheres.get(slot as usize).copied().flatten().map_or(0, |s| {
                                        draw_level((s.truncate() - frame.camera_pos).length() - s.w)
                                    });
                                    window | (thumb.levels[0] < level) as usize | ((thumb.levels[1] < level) as usize) << 1
                                };
                                let mut start = slots.start;
                                while start < slots.end {
                                    if !on(start) {
                                        start += 1;
                                        continue;
                                    }
                                    let s = state(start);
                                    let mut end = start + 1;
                                    while end < slots.end && on(end) && state(end) == s {
                                        end += 1;
                                    }
                                    let group = match pre_body.filter(|_| s & 4 != 0) {
                                        Some((g, _)) => g[s & 3].as_ref().or(g[0].as_ref()),
                                        None => thumb.filter(|_| s != 0).and_then(|t| t.groups[s - 1].as_ref()),
                                    };
                                    pass.set_bind_group(1, group.unwrap_or(model.group(prim.material, frame.time)), &[]);
                                    draw(pass, start..end);
                                    start = end;
                                }
                            }
                        }
                    }
                }
            }
        };
        // A `distort.shadert` model over the 256 × 256 copy (`Pipelines::cloak`).
        let draw_distort = |pass: &mut wgpu::RenderPass<'_>, model: &GpuModel, d: Distort| -> usize {
            // Per model: mem 42 (base colour), mem 53 (tint), mem 51.x (texgen.x) and the third pass's texture
            // (the model's own, flags bit 1, else `__envmap__`).
            let own = (d.own_texture || d.model_uv_pass).then(|| model.textures.first()).flatten().map(|t| t.create_view(&Default::default()));
            let params = MaterialParams {
                base_color: d.color,
                tint: d.second,
                scale: [1.0; 2],
                kind: 0,
                flags: 1 | (u32::from(own.is_some() && d.own_texture) << 1) | (u32::from(own.is_some() && d.model_uv_pass) << 2),
                alpha_ref: 0.0,
                mask_alpha: 0.0,
                uv_scroll: [0.0; 2],
                _pad: [d.light_dir[0], d.light_dir[1], d.light_dir[2], 0.0],
                texgen: [d.normal_scale, d.ambient, d.light_color, 0.0],
            };
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("distort-material"), contents: bytemuck::bytes_of(&params), usage: wgpu::BufferUsages::UNIFORM });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("distort"),
                layout: &self.material_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&targets.cloak.texture) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(own.as_ref().unwrap_or(&self.white)) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            pass.set_pipeline(if d.depth_write { &p.cloak } else { &p.cloak_no_z });
            pass.set_bind_group(1, &group, &[]);
            pass.set_vertex_buffer(1, model.instance_buffer.slice(..));
            let mut n = 0;
            for batch in model.batches.iter().filter(|b| box_in_frustum(&planes, b.bounds.get())) {
                n += 1;
                let prim = &model.primitives[batch.primitive];
                pass.set_vertex_buffer(0, prim.vertices.slice(..));
                pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..prim.index_count, 0, batch.instances.clone());
            }
            n
        };
        if phase4 {
            // FUN_00562318: the target with the view's camera (its viewport and aspect reset to the target's,
            // `fbglow::phase4_camera`); FUN_00561A50 clears colour and depth (manager +0x28E0: zero) and draws the sky hat's
            // second mesh mirrored (FUN_0025C1E8 with its mirror flag, fog off, no z write, colour mask 0xF); then the
            // phase's renderers (the additive slot) and the road reflection list (FUN_00253F48).
            let u = FrameUniform {
                view_proj: zbuf::frame_depth(fbglow::phase4_camera(steady.view_proj)).to_cols_array(),
                sky_view_proj: zbuf::frame_depth(fbglow::phase4_camera(fbglow::reflection_sky(steady.sky_view_proj))).to_cols_array(),
                fog_color: [uniform.fog_color[0], uniform.fog_color[1], uniform.fog_color[2], 1.0],
                picture: [uniform.picture[0], 0.0, 0.0, 0.0],
                ..uniform
            };
            queue.write_buffer(&self.reflect.buffer, 0, bytemuck::bytes_of(&u));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("phase 4 target"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.reflect.msaa.as_ref().unwrap_or(&self.reflect.view),
                    depth_slice: None,
                    resolve_target: self.reflect.msaa.as_ref().map(|_| &self.reflect.view),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.reflect.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.reflect.group, &[]);
            pass.set_pipeline(&p.sky);
            for model in self.models.iter().filter(|m| m.visible && !m.overlay) {
                let mut bound = false;
                for batch in model.batches.iter().filter(|b| b.pass == Pass::SkyReflect) {
                    if !bound {
                        pass.set_vertex_buffer(1, model.instance_buffer.slice(..));
                        bound = true;
                    }
                    let prim = &model.primitives[batch.primitive];
                    pass.set_bind_group(1, model.group(prim.material, frame.time), &[]);
                    pass.set_vertex_buffer(0, prim.vertices.slice(..));
                    pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..prim.index_count, 0, batch.instances.clone());
                }
            }
            if let Some(step) = &additive_step {
                draw_steps(&mut pass, std::slice::from_ref(step), &mut drawn);
            }
            draw_layers(&mut pass, 3);
        }
        let last_store = if resolve_target.is_some() && overlay.is_none() && last { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store };
        // With an effect's copy the pass ends after the pickups and a last pass resumes it.
        let end_store = if late_copy { wgpu::StoreOp::Store } else { last_store };
        // With the sun the pass ends before its chain reads the frame and a last pass resumes it.
        let final_store = if sun.is_some() || trail.is_some() { wgpu::StoreOp::Store } else { end_store };
        // With the glow the scene pass ends before it and a second pass resumes the multisampled buffer.
        let enhance = targets.options.scene();
        let scene_store = if glow.is_some() || enhance { wgpu::StoreOp::Store } else { final_store };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                // With a cloak the first part resolves into the copy's source (the scene target is written by the
                // second part's resolve); with the glow, the part up to phase 4 resolves into the scene target.
                resolve_target: if cloaked && !phase4 { targets.cloak.resolve.as_ref() } else { resolve_target },
                ops: wgpu::Operations {
                    // FUN_0052A3F8 at 0x511890 clears to `m_clearColor` with alpha 0 (no alpha byte packed; glow.md
                    // "Frame alpha").
                    load: if first { wgpu::LoadOp::Clear(wgpu::Color { r: cr as f64, g: cg as f64, b: cb as f64, a: 0.0 }) } else { wgpu::LoadOp::Load },
                    // The multisampled buffer is only needed until it is resolved (or the overlay pass or the
                    // next view loads it).
                    store: if cloaked || phase4 || glow.is_some() || enhance || sos_draw.is_some() || cone_draw.is_some() { wgpu::StoreOp::Store } else { scene_store },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: self.gpu_timer.as_ref().filter(|_| first).map(|t| t.writes(0)),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if let Some([x, y, w, h]) = viewport {
            pass.set_viewport(x, y, w, h, 0.0, 1.0);
            pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
            pass.set_pipeline(&self.pipelines.color_filter);
            pass.set_bind_group(0, &self.clear_group, &[]);
            pass.draw(0..3, 0..1);
        }
        pass.set_bind_group(0, &self.camera_group, &[]);
        // The steps a..b, with pass 0x80 where it falls among them: the colour filter (slot 12, FUN_001DD9E0; city.md
        // "mccolorfilter") and the sense of speed (slot 14): the pass ends so its source can read the frame and the
        // depth, and resumes (resolving where the part before it did) for the layers.
        macro_rules! steps_with_pass_0x80 {
            ($a:expr, $b:expr, $resolve:expr, $store:expr) => {{
                let (a, b) = ($a, $b);
                match pass_0x80.filter(|&i| a <= i && i < b) {
                    Some(i) => {
                        draw_steps(&mut pass, &steps[a..i], &mut drawn);
                        if frame.color_filter[3] > 0.0 {
                            pass.set_pipeline(&p.color_filter);
                            pass.draw(0..3, 0..1);
                        }
                        // The headlight cone (slot 13): its count reads the depth, then its two sprites draw.
                        if let Some(c) = cone_draw {
                            drop(pass);
                            self.cone.run(queue, &mut encoder, &targets.cone, c, depth, &zbuf::frame_depth(frame.view_proj));
                            pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                                label: Some("scene (after the headlight cone's count)"),
                                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                    view: color,
                                    depth_slice: None,
                                    resolve_target: $resolve,
                                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: if sos_draw.is_some() { wgpu::StoreOp::Store } else { $store } },
                                })],
                                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                                    view: depth,
                                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                                    stencil_ops: None,
                                }),
                                timestamp_writes: None,
                                occlusion_query_set: None,
                                multiview_mask: None,
                            });
                            self.cone.composite(&mut pass, &targets.cone);
                            pass.set_bind_group(0, &self.camera_group, &[]);
                        }
                        if let Some(s) = &sos_draw {
                            drop(pass);
                            // With MSAA the frame so far is in the part's resolve target (the cloak's when a cloaked
                            // car redirects it), else in the scene target itself.
                            let source = usize::from(targets.msaa.is_some() && cloaked && !phase4 && targets.cloak.resolve.is_some());
                            self.sos.run(queue, &mut encoder, &targets.sos, s, source, &zbuf::frame_depth(frame.view_proj), |pass| {
                                let Some(mv) = &self.sos_movers else { return };
                                pass.set_vertex_buffer(1, mv.instances.slice(..));
                                for &(model, primitive, instance) in &mv.draws {
                                    let Some(prim) = self.models.get(model).and_then(|m| m.primitives.get(primitive)) else { continue };
                                    pass.set_vertex_buffer(0, prim.vertices.slice(..));
                                    pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                                    pass.draw_indexed(0..prim.index_count, 0, instance..instance + 1);
                                }
                            });
                            pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                                label: Some("scene (after the sense of speed's source)"),
                                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                    view: color,
                                    depth_slice: None,
                                    resolve_target: $resolve,
                                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: $store },
                                })],
                                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                                    view: depth,
                                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                                    stencil_ops: None,
                                }),
                                timestamp_writes: None,
                                occlusion_query_set: None,
                                multiview_mask: None,
                            });
                            self.sos.layers(&mut pass, &targets.sos, sos::SosUniform::new(s, targets.size).count[0]);
                            pass.set_bind_group(0, &self.camera_group, &[]);
                        }
                        draw_steps(&mut pass, &steps[i..b], &mut drawn);
                    }
                    None => draw_steps(&mut pass, &steps[a..b], &mut drawn),
                }
            }};
        }
        if phase4 {
            draw_steps(&mut pass, &steps[..phase4_at], &mut drawn);
            drop(pass);
            self.glow.phase4(queue, &mut encoder, &targets.glow, glow.as_ref());
            pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene (after phase 4's sprites)"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: if cloaked { targets.cloak.resolve.as_ref() } else { resolve_target },
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.glow.alpha);
            pass.set_bind_group(0, &targets.glow.groups[4], &[]);
            pass.draw(0..3, 0..1);
            pass.set_bind_group(0, &self.camera_group, &[]);
            steps_with_pass_0x80!(phase4_at, split, if cloaked { targets.cloak.resolve.as_ref() } else { resolve_target }, wgpu::StoreOp::Store);
        } else {
            let store = if cloaked || glow.is_some() { wgpu::StoreOp::Store } else { scene_store };
            steps_with_pass_0x80!(0, split, if cloaked { targets.cloak.resolve.as_ref() } else { resolve_target }, store);
        }
        if cloaked || late_copy {
            // The copy: the view's rectangle (the camera viewport DAT_0070E50C +0x16C..+0x178) over 0..256. The
            // Disruptor's copies the whole frame (0, 0, W, H), the same rectangle with its one local player.
            let (tw, th) = (targets.size.0 as f32, targets.size.1 as f32);
            let rect = viewport.map_or([0.0, 0.0, 1.0, 1.0], |[x, y, w, h]| [x / tw, y / th, w / tw, h / th]);
            queue.write_buffer(&targets.cloak.rect, 0, bytemuck::cast_slice(&rect));
        }
        if cloaked {
            drop(pass);
            {
                let mut grab = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("cloak copy"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.cloak.texture,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                grab.set_pipeline(&self.grab_pipeline);
                grab.set_bind_group(0, &targets.cloak.grab_group, &[]);
                grab.draw(0..3, 0..1);
            }
            pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene (after the cloak copy)"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: scene_store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some([x, y, w, h]) = viewport {
                pass.set_viewport(x, y, w, h, 0.0, 1.0);
                pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
            }
            pass.set_bind_group(0, &self.camera_group, &[]);
            for model in self.models.iter().filter(|m| m.visible && !m.overlay) {
                let Some(d) = model.cloak.filter(|d| d.site == DistortSite::Cloak) else { continue };
                drawn += draw_distort(&mut pass, model, d);
            }
            draw_steps(&mut pass, &steps[split..], &mut drawn);
        }
        if enhance {
            // PC-only: the occlusion and the reflections read the resolved frame and its depth, then go over it.
            drop(pass);
            self.enhance_pipelines.run(queue, &mut encoder, &targets.enhance, &targets.options, zbuf::frame_depth(frame.view_proj), frame.camera_pos, viewport, frame.sky_base < 1.0);
            pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene (after the picture options)"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: if glow.is_some() { wgpu::StoreOp::Store } else { final_store } },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some([x, y, w, h]) = viewport {
                pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
            }
            self.enhance_pipelines.composite(&mut pass, &targets.enhance);
            if let Some([x, y, w, h]) = viewport {
                pass.set_viewport(x, y, w, h, 0.0, 1.0);
            }
            pass.set_bind_group(0, &self.camera_group, &[]);
        }
        if let Some(g) = &glow {
            // The chain reads the resolved frame: end the scene pass, run steps 1..5, then resume with the composite.
            drop(pass);
            self.glow.run(queue, &mut encoder, &targets.glow, g);
            pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene (after the frame-buffer glow)"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: final_store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.glow.composite);
            pass.set_bind_group(0, &targets.glow.groups[2], &[]);
            pass.draw(0..3, 0..1);
            pass.set_bind_group(0, &self.camera_group, &[]);
        }
        draw_layers(&mut pass, 1);
        if let Some(t) = trail {
            // FUN_001D0420 (0x511D08, after the sparks): the head points' copies read the frame's depth, so the pass
            // ends for them and resumes for the strips.
            drop(pass);
            self.trails.copy(queue, &mut encoder, &targets.trails, t);
            pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene (after the light trails' copies)"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: if sun.is_some() { wgpu::StoreOp::Store } else { end_store } },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.trails.strips(queue, &mut pass, t, offset);
            pass.set_bind_group(0, &self.camera_group, &[]);
        }
        if let Some((s, glow_group)) = &sun {
            // FUN_0024E230's occlusion quads into the frame alpha, then the pass ends so FUN_0024DEC8's chain can read
            // the frame, and a last pass draws the disc and the billboard (sun.rs).
            queue.write_buffer(&targets.sun.buffer, 0, bytemuck::bytes_of(&sun::SunUniform::new(s, zbuf::frame_depth(frame.view_proj), targets.sun.size)));
            pass.set_bind_group(0, &targets.sun.groups[2], &[]);
            pass.set_bind_group(1, *glow_group, &[]);
            pass.set_pipeline(&self.sun.clear);
            pass.draw(0..6, 0..1);
            pass.set_pipeline(&self.sun.mark);
            pass.draw(0..6, 0..1);
            drop(pass);
            self.sun.run(&mut encoder, &targets.sun, s);
            pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene (after the sun's chain)"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: end_store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &targets.sun.groups[2], &[]);
            pass.set_bind_group(1, *glow_group, &[]);
            pass.set_pipeline(&self.sun.disc_alpha);
            pass.draw(0..6, 1..2);
            pass.set_pipeline(&self.sun.disc);
            pass.draw(0..6, 1..2);
            pass.set_pipeline(&self.sun.billboard);
            pass.draw(0..6, 2..3);
            pass.set_bind_group(0, &self.camera_group, &[]);
        }
        draw_layers(&mut pass, 2);
        draw_steps(&mut pass, &post_steps, &mut drawn);
        // The effects after the pickups (`set_effects`): each effect model ends the pass, copies the frame so far into
        // the 256 × 256 texture (FUN_002F4550 / FUN_0052AFB0: RGB only, its alpha the paint render's 0x80) and resumes;
        // each quad of an `AdditiveWrap` layer does the same with the whole frame.
        let mut copied = 0;
        let bolt_fog = self.bolt_state.fog(view, trail.is_some_and(|t| !t.samples.is_empty()), sun.is_some());
        for e in &self.effects {
            let model = effect_model(e).and_then(|m| Some((m, m.cloak?)));
            let wrap = wrap_layer(e);
            if let (Effect::Layer(id), None) = (*e, wrap) {
                if let Some(layer) = self.dynamic.get(id.0).filter(|l| l.view.is_none_or(|v| v == view)) {
                    draw_layer(&mut pass, layer, bolt_fog);
                }
            }
            for quad in 0..wrap.map_or(model.is_some() as u32, |l| l.index_count / 6) {
                drop(pass);
                {
                    let mut grab = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("effect copy"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: if wrap.is_some() { &targets.cloak.frame_copy.0 } else { &targets.cloak.texture },
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    grab.set_pipeline(if wrap.is_some() { &self.frame_copy_pipeline } else { &self.grab_pipeline });
                    grab.set_bind_group(0, &targets.cloak.late_grab_group, &[]);
                    grab.draw(0..3, 0..1);
                }
                copied += 1;
                pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("scene (after an effect's copy)"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color,
                        depth_slice: None,
                        resolve_target,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: if copied < copies { wgpu::StoreOp::Store } else { last_store } },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                if let Some([x, y, w, h]) = viewport {
                    pass.set_viewport(x, y, w, h, 0.0, 1.0);
                    pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
                }
                pass.set_bind_group(0, &self.camera_group, &[]);
                if let Some((model, d)) = model {
                    drawn += draw_distort(&mut pass, model, d);
                } else if let Some(DynLayer { group, identity, vertices: Some(v), indices: Some(i), .. }) = wrap {
                    pass.set_pipeline(&p.additive_wrap);
                    pass.set_bind_group(1, group, &[]);
                    pass.set_bind_group(2, &targets.cloak.frame_copy.1, &[]);
                    pass.set_vertex_buffer(0, v.slice(..));
                    pass.set_vertex_buffer(1, identity.slice(..));
                    pass.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(quad * 6..quad * 6 + 6, 0, 0..1);
                }
            }
        }
        let total = drawn;
        drop(pass);
        if let (Some(d), Some(t)) = (&self.dlss, &targets.dlss) {
            let now = motion::Camera::of(steady);
            let before = t.cameras.borrow()[0].get(view).copied().filter(|_| t.follows.get()).unwrap_or(now);
            let models = self.models.iter().filter(|m| m.visible && !m.overlay);
            d.motion.run(device, queue, &mut encoder, &t.motion, models, &now, &before, offset, viewport, view, uniform.car_dent, self.frame.get());
        }
        if overlay.is_some() {
            self.draw_overlay(&mut encoder, (color, resolve_target), depth, frame.time, viewport, last);
        }
        queue.submit([encoder.finish()]);
        total
    }

    /// The frame values of view `view`, `w` x `h` pixels, moved by `offset` (clip units) with its textures' levels moved
    /// by `bias`.
    fn frame_uniform(&self, frame: &Frame, [w, h]: [f32; 2], view: usize, single: bool, offset: [f32; 2], bias: f32) -> FrameUniform {
        FrameUniform {
            // GU-181: the frame's 16-bit Z (`zbuf::frame_depth`: LessEqual on the stored value is GEQUAL on the GS Z).
            view_proj: zbuf::frame_depth(frame.view_proj).to_cols_array(),
            sky_view_proj: zbuf::frame_depth(frame.sky_view_proj).to_cols_array(),
            // w: the sky hat's base colour factor (vs_sky).
            camera_pos: frame.camera_pos.extend(frame.sky_base).to_array(),
            // w: the main view's sky alpha (vs_sky).
            fog_color: [frame.fog_color[0], frame.fog_color[1], frame.fog_color[2], SKY_ALPHA],
            fog: [frame.fog_start, frame.fog_end, frame.fog_max, (frame.fog_max > 0.0) as u32 as f32],
            color_filter: frame.color_filter,
            // z: 1 when this view drew the environment map (the `__envmap__` passes are drawn).
            // w: the view, which picks the props' fade (`set_view_fades`).
            time: [frame.time, if self.ps2_mips { ps2_lod_offset(single) } else { 0.0 }, frame.env_map.is_some() as u32 as f32, view.min(FADE_VIEWS - 1) as f32],
            // zw: the view's size in pixels (the AA1 edge draw's screen distances, `vs_aa1_edge`).
            view: {
                // y: the last HUD draw left the arrow's rig with a full ambient (GU-182).
                let full = frame.overlay_rig.is_some_and(|(_, _, a)| a.iter().all(|&c| c >= 1.0));
                [rider::fov_factor(frame.fov), full as u32 as f32, w, h]
            },
            picture: [1.0 / frame.picture, offset[0], offset[1], bias],
            car_rig: rig_rows(frame.car_rig),
            object_rigs: self.object_rigs,
            car_dent: std::array::from_fn(|r| {
                let t = &frame.car_dent[r / 4];
                let k = (r % 4) * 4;
                [t[k], t[k + 1], t[k + 2], t[k + 3]]
            }),
        }
    }

    /// The overlay models (`Frame::overlay_view_proj`) over the frame, with `overlay_buffer` written.
    fn draw_overlay(&self, encoder: &mut wgpu::CommandEncoder, (color, resolve_target): (&wgpu::TextureView, Option<&wgpu::TextureView>), depth: &wgpu::TextureView, time: f32, viewport: Option<[f32; 4]>, last: bool) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: if resolve_target.is_some() && last { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store } },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if let Some([x, y, w, h]) = viewport {
            pass.set_viewport(x, y, w, h, 0.0, 1.0);
            pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
        }
        pass.set_bind_group(0, &self.overlay_group, &[]);
        let p = &self.pipelines;
        for (step, pipeline) in [(Pass::Opaque, &p.opaque), (Pass::Default, &p.blend_pass), (Pass::Additive, &p.additive), (Pass::Translucent, &p.translucent)] {
            pass.set_pipeline(pipeline);
            for model in self.models.iter().filter(|m| m.visible && m.overlay) {
                pass.set_vertex_buffer(1, model.instance_buffer.slice(..));
                for batch in model.batches.iter().filter(|b| b.pass == step) {
                    let prim = &model.primitives[batch.primitive];
                    pass.set_bind_group(1, model.group(prim.material, time), &[]);
                    pass.set_vertex_buffer(0, prim.vertices.slice(..));
                    pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..prim.index_count, 0, batch.instances.clone());
                }
            }
        }
    }

    /// The layers of `set_loose` over the upscaled frame.
    fn draw_loose(&self, device: &wgpu::Device, queue: &wgpu::Queue, targets: &Targets, d: &DlssTargets, views: &[(Frame, Option<[f32; 4]>)]) {
        let layers = |view: usize| self.dynamic.iter().filter(move |l| l.loose && 0 < l.index_count && l.view.is_none_or(|v| v == view));
        let [x, y] = d.jitter(targets.size);
        let sizes = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("loose"), contents: bytemuck::cast_slice(&[x, y, d.size.0 as f32, d.size.1 as f32]), usage: wgpu::BufferUsages::UNIFORM });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("loose"),
            layout: &self.loose_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&d.motion.depth) }, wgpu::BindGroupEntry { binding: 1, resource: sizes.as_entire_binding() }],
        });
        for (k, (frame, rect)) in views.iter().enumerate().filter(|&(k, _)| layers(k).next().is_some()) {
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("past the upscale") });
            let (w, h) = (d.size.0 as f32, d.size.1 as f32);
            let [x, y, w, h] = rect.map_or([0.0, 0.0, w, h], |[x, y, rw, rh]| [x * w, y * h, rw * w, rh * h]);
            let uniform = self.frame_uniform(frame, [w, h], k, views.len() == 1, [0.0; 2], 0.0);
            queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("past the upscale"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &d.output, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &d.overlay_depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_viewport(x, y, w, h, 0.0, 1.0);
            pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
            pass.set_bind_group(0, &self.camera_group, &[]);
            pass.set_bind_group(2, &group, &[]);
            for l in layers(k) {
                let (Some(vertices), Some(indices)) = (&l.vertices, &l.indices) else { continue };
                pass.set_pipeline(match l.kind {
                    DynKind::Blend => &self.pipelines.loose[0],
                    DynKind::BlendUnfogged => &self.pipelines.loose[1],
                    DynKind::Additive => &self.pipelines.loose[2],
                    DynKind::AdditiveUnfogged => &self.pipelines.loose[3],
                    _ => continue,
                });
                pass.set_bind_group(1, &l.group, &[]);
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.set_vertex_buffer(1, l.identity.slice(..));
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..l.index_count, 0, 0..1);
            }
            drop(pass);
            queue.submit([encoder.finish()]);
        }
    }

    /// The finished scene through DLSS into its output, and the overlay models over that: they have their own camera, so
    /// they are drawn at the output's size, past the upscale.
    fn upscale(&self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &wgpu::TextureView, targets: &Targets, d: &DlssTargets, views: &[(Frame, Option<[f32; 4]>)]) {
        let Some(dlss) = &self.dlss else { return };
        let mut feature = d.feature.borrow_mut();
        if feature.is_none() {
            // wgpu does not see DLSS write the output, and clears a texture it holds for unwritten at its first use.
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("DLSS output") });
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("DLSS output"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &d.output, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            queue.submit([encoder.finish()]);
            *feature = dlss.sdk.feature(queue, targets.size, d.size, d.mode).map_err(|e| log::error!("DLSS: {e}")).ok();
        }
        let now = mc3_assets::time::Instant::now();
        let ms = d.last.replace(Some(now)).map_or(0.0, |t| (now - t).as_secs_f32() * 1000.0);
        if let Some(f) = &*feature {
            let inputs = mc3_dlss::Inputs {
                color: scene,
                depth: &d.motion.depth,
                motion: &d.motion.motion,
                output: &d.output,
                jitter: d.jitter(targets.size),
                reset: !d.follows.get(),
                frame_ms: ms.min(200.0),
            };
            if let Err(e) = f.evaluate(queue, &inputs) {
                log::error!("DLSS: {e}");
            }
        }
        self.draw_loose(device, queue, targets, d, views);
        d.count.set(d.count.get().wrapping_add(1));
        let overlay = self.models.iter().any(|m| m.visible && m.overlay);
        for (k, (frame, rect)) in views.iter().enumerate().filter(|_| overlay) {
            let Some(vp) = frame.overlay_view_proj else { continue };
            let (w, h) = (d.size.0 as f32, d.size.1 as f32);
            let viewport = rect.map(|[x, y, rw, rh]| [x * w, y * h, rw * w, rh * h]);
            let uniform = self.frame_uniform(frame, viewport.map_or([w, h], |v| [v[2], v[3]]), k, views.len() == 1, [0.0; 2], 0.0);
            queue.write_buffer(&self.overlay_buffer, 0, bytemuck::bytes_of(&overlay_uniform(uniform, frame, vp)));
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("overlay") });
            self.draw_overlay(&mut encoder, (&d.output, None), &d.overlay_depth, frame.time, viewport, true);
            queue.submit([encoder.finish()]);
        }
    }

    /// A car's paint map with its lights and with the view's environment map over it (paint.wgsl).
    fn draw_paint(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, draw: &PaintDraw, env: bool) {
        let Some(model) = self.models.get(draw.model.0) else { return };
        let t = &draw.textures;
        let view = |i: usize| model.textures.get(i).map(|t| t.create_view(&Default::default()));
        let (Some(base), Some(ramp), Some(lit), Some(trim)) = (view(t.base), view(t.ramp), view(t.lit), view(t.trim)) else { return };
        let spots = draw.lights.iter().filter(|l| l.alpha != 0 && 0.0 < l.half).take(PAINT_SPOTS);
        let mut u = PaintUniform { info: [0, draw.additive as u32, (env && draw.reflect) as u32, 0], spots: [[[0.0; 4]; 2]; PAINT_SPOTS] };
        for l in spots {
            let [r, g, b] = l.color.map(f32::from);
            u.spots[u.info[0] as usize] = [[l.centre[0], l.centre[1], l.half, 0.0], [r, g, b, f32::from(l.alpha)]];
            u.info[0] += 1;
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("paint"), contents: bytemuck::bytes_of(&u), usage: wgpu::BufferUsages::UNIFORM });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("paint"),
            layout: &self.paint_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&base) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&ramp) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.env.view) },
            ],
        });
        let target = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("paint"),
            color_attachments: &[target(&lit), target(&trim)],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.paint_pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The view's car environment map (vu1.md "The environment map"), drawn before its scene as the game's pass 8
    /// rebuilds it before the cars' passes 0x100 / 0x400: FUN_00562730 clears it to manager +0x28E0 (zero), FUN_00563C58
    /// draws the city objects of `set_env_mask` with their textures' thumbnails (DAT_006BE588 = manager +0xC = 1), FUN_00562F68
    /// writes the intensity into its alpha (a `none` sprite with colour alpha +0xB8, colour mask 8: the clear here),
    /// draws the sky hat's second mesh from the environment camera and adds the backdrop over the whole target.
    /// In the garage the mask also holds every garage prop (FUN_00563C58's passes 2 and 0x20). Interim (GU-126): the
    /// glows of FUN_005641E8 are not drawn.
    fn draw_env_map(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, main: &FrameUniform, env: &envmap::EnvMap) {
        let u = FrameUniform { view_proj: envmap::gs_pixel(envmap::gs_depth(env.view_proj)).to_cols_array(), sky_view_proj: envmap::gs_pixel(envmap::gs_depth(env.sky_view_proj)).to_cols_array(), fog_color: [0.0, 0.0, 0.0, 1.0], fog: [0.0, 1.0, 0.0, 0.0], time: [main.time[0], main.time[1], env.scroll, env_alpha(env.intensity)], picture: [1.0, 0.0, 0.0, 0.0], camera_pos: env.eye.extend(main.camera_pos[3]).to_array(), ..*main };
        queue.write_buffer(&self.env.buffer, 0, bytemuck::bytes_of(&u));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("envmap"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.env.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: env_alpha(env.intensity) as f64 }), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.env.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.env.group, &[]);
        for model in self.models.iter().filter(|m| m.visible) {
            let Some(mask) = &model.env_mask else { continue };
            pass.set_vertex_buffer(1, model.instance_buffer.slice(..));
            for (step, pipelines, rgb) in &self.env.city {
                for batch in model.batches.iter().filter(|b| b.pass == *step) {
                    if !batch.instances.clone().any(|k| mask[k as usize]) {
                        continue;
                    }
                    let prim = &model.primitives[batch.primitive];
                    // Every texture that has a thumbnail draws it.
                    let thumb = model.thumb(prim.material, main.time[0]).and_then(|t| {
                        let s = (t.levels[0] != u32::MAX) as usize | ((t.levels[1] != u32::MAX) as usize) << 1;
                        s.checked_sub(1).and_then(|s| t.groups[s].as_ref())
                    });
                    pass.set_bind_group(1, thumb.unwrap_or(model.group(prim.material, main.time[0])), &[]);
                    pass.set_vertex_buffer(0, prim.vertices.slice(..));
                    pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                    for pipeline in if batch.rgb_only { rgb } else { pipelines } {
                        pass.set_pipeline(pipeline);
                        for k in batch.instances.clone().filter(|&k| mask[k as usize]) {
                            pass.draw_indexed(0..prim.index_count, 0, k..k + 1);
                        }
                    }
                }
            }
        }
        pass.set_pipeline(&self.env.sky);
        for model in self.models.iter().filter(|m| m.visible && !m.overlay) {
            let mut bound = false;
            for batch in model.batches.iter().filter(|b| b.pass == Pass::SkyReflect) {
                if !bound {
                    pass.set_vertex_buffer(1, model.instance_buffer.slice(..));
                    bound = true;
                }
                let prim = &model.primitives[batch.primitive];
                pass.set_bind_group(1, model.group(prim.material, main.time[0]), &[]);
                pass.set_vertex_buffer(0, prim.vertices.slice(..));
                pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..prim.index_count, 0, batch.instances.clone());
            }
        }
        if let Some(group) = &self.env.backdrop {
            pass.set_pipeline(&self.env.backdrop_pipeline);
            pass.set_bind_group(1, group, &[]);
            pass.draw(0..3, 0..1);
        }
        // FUN_005641E8 (after FUN_00562F68 at 0x24AB64): the glows through the sprite program, from the orthographic
        // camera +0x3C (`envmap::glow_triangles`).
        if let Some(EnvGlowLayer { group, identity, vertices: Some(v), count, .. }) = &self.env.glow {
            if *count > 0 {
                pass.set_bind_group(1, group, &[]);
                pass.set_vertex_buffer(0, v.slice(..));
                pass.set_vertex_buffer(1, identity.slice(..));
                for p in &self.env.glow_pipelines {
                    pass.set_pipeline(p);
                    pass.draw(0..*count, 0..1);
                }
            }
        }
        drop(pass);
        // Pass 0x100's FUN_00562D60 → FUN_003B53A8: the whole map drawn into `__specular__` (FUN_0052AFB0(0, 0, 64, 64,
        // 0, 0, 256, 256) with RGBAQ 0x80FFFFFF, halved in RGB), overwriting every channel.
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("__specular__"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.env.specular,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.env.group, &[]);
        pass.set_bind_group(1, &self.env.specular_source, &[]);
        pass.set_pipeline(&self.env.specular_pipeline);
        pass.draw(0..3, 0..1);
    }

    /// Model draw calls before culling (every batch of the visible models; a batch drawn in two steps counts once).
    pub fn draw_calls(&self) -> usize {
        self.models.iter().filter(|m| m.visible).map(|m| m.batches.len()).sum()
    }

    /// Model draw calls issued by the last `render` after frustum culling.
    pub fn drawn(&self) -> usize {
        self.drawn.get()
    }
}

/// The mip chain of an RGBA8 image, level 0 first: each level is a 2x2 box filter of the previous one (odd sizes
/// clamp the last row/column). The exported glTF textures carry level 0 only; the PS2 mips are not exported (F-05).
fn mip_chain(width: u32, height: u32, rgba: &[u8]) -> (u32, Vec<u8>) {
    let mut data = rgba.to_vec();
    let (mut w, mut h) = (width, height);
    let mut prev = rgba.to_vec();
    let mut levels = 1;
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let px = |sx: u32, sy: u32| prev[((sy.min(h - 1) * w + sx.min(w - 1)) * 4 + c) as usize] as u32;
                    let sum = px(2 * x, 2 * y) + px(2 * x + 1, 2 * y) + px(2 * x, 2 * y + 1) + px(2 * x + 1, 2 * y + 1);
                    next[((y * nw + x) * 4 + c) as usize] = ((sum + 2) / 4) as u8;
                }
            }
        }
        data.extend_from_slice(&next);
        prev = next;
        (w, h) = (nw, nh);
        levels += 1;
    }
    (levels, data)
}

fn texture(device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, rgba: &[u8]) -> (wgpu::Texture, wgpu::TextureView) {
    texture_with_levels(device, queue, width, height, rgba, &[])
}

/// A texture with the given lower mip levels (level 1 first), or a generated chain when there are none.
/// A texture the renderer draws into (`TextureData::target`).
fn target_texture(device: &wgpu::Device, queue: &wgpu::Queue, t: &mc3_assets::TextureData) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("drawn scene texture"),
            size: wgpu::Extent3d { width: t.width, height: t.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &t.rgba,
    );
    let view = texture.create_view(&Default::default());
    (texture, view)
}

fn texture_with_levels(device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, rgba: &[u8], levels: &[Vec<u8>]) -> (wgpu::Texture, wgpu::TextureView) {
    // Rgba8Unorm: no sRGB conversion (the PS2 output is not gamma-managed either).
    let (mip_level_count, data) = if levels.is_empty() {
        mip_chain(width, height, rgba)
    } else {
        (1 + levels.len() as u32, [rgba].into_iter().chain(levels.iter().map(Vec::as_slice)).flatten().copied().collect())
    };
    let t = device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("scene texture"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &data,
        );
    let view = t.create_view(&Default::default());
    (t, view)
}

#[cfg(test)]
mod cull_tests {
    use super::*;

    #[test]
    fn boxes_outside_the_view_are_culled() {
        let proj = Mat4::perspective_rh(1.0, 1.0, 1.0, 100.0);
        let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        let planes = frustum_planes(&(proj * view));
        let unit = (Vec3::splat(-1.0), Vec3::splat(1.0));
        let at = |p: Vec3| world_bounds(unit, [Mat4::from_translation(p)].iter());
        assert!(box_in_frustum(&planes, at(Vec3::new(0.0, 0.0, -10.0))), "ahead");
        assert!(!box_in_frustum(&planes, at(Vec3::new(0.0, 0.0, 10.0))), "behind");
        assert!(!box_in_frustum(&planes, at(Vec3::new(0.0, 0.0, -200.0))), "past the far plane");
        assert!(!box_in_frustum(&planes, at(Vec3::new(50.0, 0.0, -10.0))), "off to the side");
        assert!(box_in_frustum(&planes, at(Vec3::new(5.5, 0.0, -10.0))), "straddling the side plane");
        // A rotated instance: the world box covers the turned extent.
        let turned = world_bounds((Vec3::new(-10.0, -1.0, -1.0), Vec3::new(10.0, 1.0, 1.0)), [Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)].iter());
        assert!((turned.1 - Vec3::new(1.0, 1.0, 10.0)).abs().max_element() < 1e-4);
        let empty = world_bounds(unit, std::iter::empty());
        assert!(!box_in_frustum(&planes, empty), "no instances");
    }
}

#[cfg(test)]
mod mip_tests {
    #[test]
    fn the_present_copy_takes_the_citys_brightness() {
        // FUN_005282E0 without a view; sd_midnight_clear's 0.298 through FUN_001DCD90.
        assert_eq!(super::display_level(None), 127);
        assert_eq!(super::display_level(Some(0.297997)), 165);
        assert_eq!(super::display_level(Some(1.0)), 255);
    }

    /// GU-183: only a prop material that brings its own alpha test leaves the prop begin's states.
    #[test]
    fn template_props_leave_the_prop_begins_states() {
        use mc3_assets::Pass;
        let hdr = [(3u8, 0u32), (4, 6), (5, 45), (9, 15), (11, 1)];
        assert_eq!(super::prop_template_pass(Pass::PropDefault, &hdr), Pass::PropTemplate);
        assert_eq!(super::prop_template_pass(Pass::Prop, &hdr), Pass::PropTemplateAlpha);
        assert_eq!(super::prop_template_pass(Pass::PropDefault, &[]), Pass::PropDefault);
        assert_eq!(super::prop_template_pass(Pass::Prop, &[(9, 7)]), Pass::Prop);
        assert_eq!(super::prop_template_pass(Pass::Decal, &hdr), Pass::Decal);
    }

    #[test]
    fn folded_car_passes_take_the_alpha_only_draw() {
        use mc3_assets::{Layer, Material, Pass, RigPasses};
        let m = |extra: RigPasses, rim: bool| Material {
            name: "m".into(), base: None, base_color: [1.0; 4],
            layer: Layer::Rig { scale: [1.0; 4], morph: false, texgen: None, tinted: false, opaque: false, extra },
            uv_scroll: [0.0; 2], tex_matrix: None, slot: None, states: Vec::new(), pass: None, pass_after_carpaint: None, sweep: None, cull: false,
            rim, rim_insert: false, brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None,
        };
        let masked = |lit| RigPasses::Masked { texgen: [0.0; 4], specular: false, lit, overlay: false };
        let mut visor = m(RigPasses::None, false);
        visor.rider = Some(mc3_assets::RiderPasses {
            class: 0x35, blend1: 0x10044, blend2: Some(0x10044), ..Default::default()
        });
        assert!(super::frame_alpha(&visor, Pass::TypeBlendAlways, true));
        visor.rider.as_mut().unwrap().blend2 = None;
        assert!(!super::frame_alpha(&visor, Pass::TypeBlendAlways, false));
        let window = m(RigPasses::Window { params: [0.0; 4] }, false);
        assert!(super::frame_alpha(&window, Pass::TypeBlendAlways, false));
        assert!(super::frame_alpha(&m(RigPasses::Emissive, false), Pass::TypeBlendAlwaysNoZ, false));
        // Under a leftover `colorwrite rgb` the frame alpha stays: no alpha draw.
        assert!(!super::frame_alpha(&m(RigPasses::Emissive, false), Pass::TypeBlendAlways, true));
        // An alpha-tested pass would need the colour draw's test in the alpha draw: not taken.
        assert!(!super::frame_alpha(&window, Pass::TypeBlend, false));
        assert!(super::frame_alpha(&m(masked(false), false), Pass::TypeBlendAlways, false));
        // The rims' program-17 chrome and the lit masked classes (programs 6 / 17: alpha lane ftoi0(mem 42.w)) write
        // their last pass's As too, under any pass and leftover mask (their own `colorwrite rgba`, always-passing).
        assert!(super::frame_alpha(&m(masked(false), true), Pass::TypeBlendAlways, false));
        assert!(super::frame_alpha(&m(masked(true), false), Pass::TypeBlend, true));
        let shiny = |texture| m(RigPasses::Shiny { no_alpha: false, specular: false, texture }, false);
        assert!(super::frame_alpha(&shiny(None), Pass::TypeBlendGequal, false));
        assert!(super::frame_alpha(&shiny(Some(0)), Pass::TypeBlendGequal, false));
        // `colored_glass`: pass 2's own `colorwrite rgba` and test, whatever pass 1's mask.
        assert!(super::frame_alpha(&m(RigPasses::GlassMap, false), Pass::TypeBlend, true));
        assert!(!super::frame_alpha(&m(RigPasses::None, false), Pass::TypeBlendAlways, false));
        // Carpaint (GU-126): its passes' As when drawn as program 13 (a paint map or a vinyl bound), not the stand-in.
        let paint = |paint: Option<usize>| Material { layer: Layer::CarPaint { paint, vinyl: None, params: [0.0, 0.2, 0.9, 0.99] }, ..window.clone() };
        assert!(super::frame_alpha(&paint(Some(0)), Pass::TypeBlendAlways, false));
        assert!(!super::frame_alpha(&paint(None), Pass::TypeBlendAlways, false));
        assert!(!super::frame_alpha(&paint(Some(0)), Pass::TypeBlendAlways, true));
    }

    #[test]
    fn aa1_runs_keep_each_instance_in_triangle_order() {
        assert_eq!(super::triangle_runs(3..5, 6, true).collect::<Vec<_>>(),
                   [(3..4, 0..3), (3..4, 3..6), (4..5, 0..3), (4..5, 3..6)]);
        assert_eq!(super::triangle_runs(3..5, 6, false).collect::<Vec<_>>(), [(3..5, 0..6)]);
        assert_eq!(super::triangle_runs(0..1, 0, true).count(), 0);
    }

    #[test]
    fn aa1_edge_corners_carry_their_triangle() {
        let v = |x: f32| super::GpuVertex { position: [x, 0.0, 0.0], normal: [0.0; 3], color: [1.0; 4], uv0: [0.0; 2], uv1: [0.0; 2], dent: [0.0; 4] };
        let vertices = [v(0.0), v(1.0), v(2.0), v(3.0)];
        // Two triangles sharing an edge, a trailing partial one and one with an index out of range (both dropped).
        let corners = super::aa1_edge_vertices(&vertices, &[0, 1, 2, 2, 1, 3, 0, 9, 1, 0]);
        let got: Vec<([f32; 3], [f32; 3], [f32; 3])> = corners.iter().map(|c| (c.vertex.position, c.next, c.prev)).collect();
        let p = |x: f32| [x, 0.0, 0.0];
        assert_eq!(got, [(p(0.0), p(1.0), p(2.0)), (p(1.0), p(2.0), p(0.0)), (p(2.0), p(0.0), p(1.0)), (p(2.0), p(1.0), p(3.0)), (p(1.0), p(3.0), p(2.0)), (p(3.0), p(2.0), p(1.0))]);
    }

    #[test]
    fn carpaint_leaves_its_own_colorwrite_for_the_rest_of_the_body() {
        let batch = |sweep: u8| super::Batch {
            primitive: 0,
            pass: super::Pass::Default,
            cull: true,
            sweep: Some(sweep),
            rgb_only: false,
            frame_alpha: false,
            aa1: false,
            instances: 0..1,
            bounds: std::cell::Cell::new((glam::Vec3::ZERO, glam::Vec3::ZERO)),
        };
        // In draw order: a lit part, carpaint (its list's colorwrite rgba), a part without its own colorwrite, one with
        // rgba, one with rgb, then glass (pass 0x400, the defaults again) without and with its own rgb.
        let batches = [batch(0), batch(1), batch(2), batch(2), batch(3), batch(5), batch(6)];
        let materials = [(false, None), (true, Some(15)), (false, None), (false, Some(15)), (false, Some(7)), (false, None), (false, Some(7))];
        let ordered: Vec<usize> = (0..batches.len()).collect();
        let rgb = super::rgb_only(&ordered, &batches, |b| Some(materials[b]));
        assert_eq!(rgb, [false, false, false, false, true, false, true]);
        // A carpaint with `colorwrite rgb` (not in any pack) would leave it to the parts after it.
        let materials = [(false, None), (true, Some(7)), (false, None), (false, Some(15)), (false, Some(7)), (false, None), (false, Some(7))];
        let rgb = super::rgb_only(&ordered, &batches, |b| Some(materials[b]));
        assert_eq!(rgb, [false, true, true, false, true, false, true]);
        // GU-126: carbon fibre's mem 40 follows the last upload: the car's before the tyres (material 9 on the exhaust
        // model, batch 0), 3 after a tyre (material 5, batch 1) until a carpaint (material 1, batch 3) draws.
        // Materials (index, carpaint, tyre) per batch; the glass batches (5, 6) are pass 0x400.
        let mats = [(9, false, false), (5, false, true), (8, false, false), (1, true, false), (7, false, false), (6, false, false), (4, false, true)];
        let since = super::carpaint_since_tyre(&ordered, &batches, |b| Some(mats[b]));
        assert_eq!((since[&9], since[&5], since[&8], since[&1], since[&7]), (true, true, false, false, true));
        assert!(!since.contains_key(&6) && !since.contains_key(&4));
    }

    #[test]
    fn carpaint_leaves_its_alpha_test_for_the_rest_of_the_pass() {
        // GU-126: the x_off save's order: a wheel part (no sweep), a sweep-0 part before the body's carpaint, the
        // carpaint, a sweep-0 part after it, `licenseplate` (1), `aa_trim` (3), then the glass (5, 6: pass 0x400).
        let batch = |sweep: Option<u8>| super::Batch {
            primitive: 0,
            pass: super::Pass::Default,
            cull: true,
            sweep,
            rgb_only: false,
            frame_alpha: false,
            aa1: false,
            instances: 0..1,
            bounds: std::cell::Cell::new((glam::Vec3::ZERO, glam::Vec3::ZERO)),
        };
        let batches = [batch(None), batch(Some(0)), batch(Some(0)), batch(Some(0)), batch(Some(1)), batch(Some(3)), batch(Some(5)), batch(Some(6))];
        let carpaint = [false, false, true, false, false, false, false, false];
        let ordered: Vec<usize> = (0..batches.len()).collect();
        let after = super::after_carpaint(&ordered, &batches, |b| carpaint[b]);
        assert_eq!(after, [false, false, false, true, true, true, false, false]);
        // A car without carpaint keeps the defaults' test throughout.
        assert!(super::after_carpaint(&ordered, &batches, |_| false).iter().all(|&a| !a));
    }

    #[test]
    fn a_car_draws_wheels_then_body_sweeps_then_glass() {
        // FUN_00304278: the wheel models (no sweep), then the body sweeps 0..4 in pass 0x100; FUN_003033E8 the glass
        // sweeps 5 / 6 in pass 0x400.
        let mut order: Vec<Option<u8>> = vec![Some(5), Some(1), None, Some(6), Some(0), Some(4)];
        order.sort_by_key(|&s| crate::draw_order(s));
        assert_eq!(order, vec![None, Some(0), Some(1), Some(4), Some(5), Some(6)]);
        assert_eq!(order.iter().map(|&s| crate::glass_sweep(s)).collect::<Vec<_>>(), vec![false, false, false, false, true, true]);
    }

    #[test]
    fn env_alpha_halves_the_intensity_byte() {
        // 0.374 → 95 → 48 (0x30) of 0x80; 0.15 → 38 → 19.
        assert_eq!(crate::env_alpha(crate::envmap::INTENSITY_BRIGHT), 48.0 / 128.0);
        assert_eq!(crate::env_alpha(crate::envmap::INTENSITY), 19.0 / 128.0);
    }

    #[test]
    fn mip_chain_halves_down_to_one_pixel() {
        let img: Vec<u8> = [[0u8, 0, 0, 255], [255, 255, 255, 255], [255, 255, 255, 255], [0, 0, 0, 255], [10, 10, 10, 10], [20, 20, 20, 20]]
            .concat();
        let (levels, data) = super::mip_chain(3, 2, &img);
        assert_eq!(levels, 2);
        assert_eq!(data.len(), (6 + 1) * 4);
        // 2x2 box of the top-left block (black, white / black, 10): RGB (0 + 255 + 0 + 10) / 4 rounds to 66,
        // alpha (3 * 255 + 10) / 4 to 194.
        assert_eq!(&data[24..28], &[66, 66, 66, 194]);
    }
}

fn create_depth(device: &wgpu::Device, width: u32, height: u32, samples: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            // The sense of speed's plain path reads it (`sos`, FUN_001E08E8's depth remap).
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// Renders one frame offscreen and returns tightly packed RGBA8 pixels (for screenshots and tests).
/// `ui`: an optional 2D layer and its sprites drawn over the frame.
/// 2D layers drawn in order: sprites, triangles, sprites.
pub type UiLayers<'a> = (&'a [ui::Sprite], &'a [ui::UiTriangles], &'a [ui::Sprite]);

/// Player `player`'s viewport in split-screen layout `mode` (the session's DAT_00619B10 +0x54), as fractions of the
/// frame (x, y, width, height), from the player camera's setup FUN_00515408: 0 the whole frame (one player), 1 two
/// halves side by side, 2 two halves one above the other, 3 four quarters (players 0..3 left to right, top to
/// bottom). None for a player the layout has no viewport for (FUN_00515408 leaves its camera unbound). Each
/// viewport's aspect is the display's scaled by its width / height (FUN_00530F30: DAT_0061C318 · w / h), so the
/// vertical FOV is kept.
/// A light rig as the frame uniform's rows: directions 0..2, colours 3..5, ambient 6, row 7.x = 1 when set.
fn rig_rows(rig: Option<RigTuple>) -> [[f32; 4]; 8] {
    match rig {
        Some((d, c, a)) => {
            let v = |x: [f32; 3]| [x[0], x[1], x[2], 0.0];
            [v(d[0]), v(d[1]), v(d[2]), v(c[0]), v(c[1]), v(c[2]), v(a), [1.0, 0.0, 0.0, 0.0]]
        }
        None => [[0.0; 4]; 8],
    }
}

pub fn split_viewport(mode: u32, player: u32) -> Option<[f32; 4]> {
    match (mode, player) {
        (0, 0) => Some([0.0, 0.0, 1.0, 1.0]),
        (1, 0..=1) => Some([0.5 * player as f32, 0.0, 0.5, 1.0]),
        (2, 0..=1) => Some([0.0, 0.5 * player as f32, 1.0, 0.5]),
        (3, 0..=3) => Some([0.5 * (player & 1) as f32, 0.5 * (player >> 1) as f32, 0.5, 0.5]),
        _ => None,
    }
}

pub fn render_offscreen(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &Renderer, width: u32, height: u32, views: &[(Frame, Option<[f32; 4]>)], ui: Option<(&ui::UiLayer, UiLayers, UiLayers)>) -> Result<Vec<u8>> {
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: renderer.color_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let targets = renderer.create_targets(device, width, height);
    let output = target.create_view(&Default::default());
    // The first layers go into the scene target before the post pass (`Renderer::render_with`), the second over
    // the output.
    let draw = |layer: &ui::UiLayer, view: &wgpu::TextureView, w: u32, h: u32, (sprites, triangles, over): UiLayers| {
        layer.draw(device, queue, view, w, h, sprites);
        layer.draw_triangles(device, queue, view, w, h, triangles);
        layer.draw(device, queue, view, w, h, over);
    };
    renderer.render_views(device, queue, &output, &targets, views, |view, w, h| {
        if let Some((layer, in_frame, _)) = ui {
            draw(layer, view, w, h, in_frame);
        }
    });
    if let Some((layer, _, over_output)) = ui {
        draw(layer, &output, width, height, over_output);
    }
    renderer.apply_display_level(device, queue, &output);

    let row = (width * 4).div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).context("device poll")?;
    rx.recv()?.context("map readback")?;
    let data = slice.get_mapped_range().map_err(|e| anyhow::anyhow!("map range: {e:?}"))?;
    let bgra = matches!(renderer.color_format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height as usize {
        let line = &data[y * row as usize..][..width as usize * 4];
        for px in line.chunks_exact(4) {
            out.extend_from_slice(&if bgra { [px[2], px[1], px[0], 255] } else { [px[0], px[1], px[2], 255] });
        }
    }
    Ok(out)
}

/// Per-pass GPU timings (T-09): timestamps at the start and end of the scene pass (queries 0, 1) and the post pass
/// (2, 3), resolved and copied to a readable buffer with each frame. Needs `Features::TIMESTAMP_QUERY`.
pub struct GpuTimer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    period_ns: f32,
    /// Whether the last frame had a post pass (queries 2, 3 written).
    post: std::cell::Cell<bool>,
}

impl GpuTimer {
    /// None when the device was created without timestamp queries.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<GpuTimer> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let set = device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("gpu timer"), ty: wgpu::QueryType::Timestamp, count: 4 });
        let buffer = |usage, label| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: 4 * wgpu::QUERY_SIZE as u64, usage, mapped_at_creation: false });
        Some(GpuTimer {
            set,
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, "gpu timer resolve"),
            read: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, "gpu timer read"),
            period_ns: queue.get_timestamp_period(),
            post: std::cell::Cell::new(false),
        })
    }

    fn writes(&self, first: u32) -> wgpu::RenderPassTimestampWrites<'_> {
        wgpu::RenderPassTimestampWrites { query_set: &self.set, beginning_of_pass_write_index: Some(first), end_of_pass_write_index: Some(first + 1) }
    }

    fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        let n = if self.post.get() { 4 } else { 2 };
        encoder.resolve_query_set(&self.set, 0..n, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.read, 0, n as u64 * wgpu::QUERY_SIZE as u64);
    }

    /// The last submitted frame's scene and post pass times in milliseconds (waits for the GPU).
    pub fn read(&self, device: &wgpu::Device) -> Result<(f64, Option<f64>)> {
        let slice = self.read.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely()).context("device poll")?;
        rx.recv()?.context("map timer")?;
        let t: Vec<u64> = {
            let data = slice.get_mapped_range().map_err(|e| anyhow::anyhow!("map range: {e:?}"))?;
            data.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect()
        };
        self.read.unmap();
        let ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * self.period_ns as f64 / 1e6;
        Ok((ms(t[0], t[1]), self.post.get().then(|| ms(t[2], t[3]))))
    }
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

#[cfg(test)]
mod effect_tests {
    use super::*;

    #[test]
    fn bolts_inherit_the_last_fog_setter_in_each_view() {
        let base = BoltState::default();
        assert!(base.fog(0, false, false));
        assert!(!base.fog(0, true, false));
        assert!(!base.fog(0, false, true));
        for state in [BoltState { explosion: true, ..base }, BoltState { sparks: true, ..base },
                      BoltState { pickup: true, ..base }] {
            assert!(!state.fog(0, false, false));
        }
        let rain = BoltState { snow: [false, true, false, false], ..base };
        assert!(rain.fog(0, false, false));
        assert!(!rain.fog(1, false, false));
    }

    #[test]
    fn debris_draws_once_apart_from_the_pre_marker_layers() {
        let layers = [0, 0, 0, 1, 2, 3];
        let mut seen = Vec::new();
        for stage in [DEBRIS_STAGE, 0, 1, 2, 3] {
            seen.extend(layers.iter().enumerate().filter_map(|(i, &s)| {
                (layer_stage(DynLayerId(i), Some(DynLayerId(1)), s) == stage).then_some(i)
            }));
        }
        assert_eq!(seen, [1, 0, 2, 3, 4, 5]);
    }

    #[test]
    fn traffic_models_interleave_whole_copies_and_parts() {
        let a = ModelId(0);
        let b = ModelId(1);
        let part = ModelId(2);
        let draws = vec![(1, a, 0), (3, a, 1), (2, b, 0), (3, part, 0), (4, part, 1), (3, b, 2)];
        assert_eq!(super::traffic_order(draws), [(part, 1), (a, 1), (part, 0), (b, 2), (b, 0), (a, 0)]);
        let runs = super::traffic_copies(&[0, 2, 1, 3], 2, [(7, 0..2), (8, 2..4)].into_iter());
        assert_eq!(runs[0], [(7, 0..1), (8, 2..3)]);
        assert_eq!(runs[1], [(7, 1..2), (8, 3..4)]);
    }

    /// The holders' draws in order (a shot's bolts, the effect's models, the rings' bolts), then the Disruptor's quads
    /// and sphere; the cloak keeps the shared copy.
    #[test]
    fn effect_list_order() {
        let h0 = HolderEffects { shot: Some(DynLayerId(0)), models: [None, Some(ModelId(5))], rings: Some(DynLayerId(1)) };
        let h1 = HolderEffects { shot: Some(DynLayerId(2)), models: [Some(ModelId(7)), None], rings: Some(DynLayerId(3)) };
        let e = effect_list([h0, h1], Some(DynLayerId(9)), Some(ModelId(6)));
        use Effect::*;
        assert_eq!(e, vec![Layer(DynLayerId(0)), Distort(ModelId(5)), Layer(DynLayerId(1)), Layer(DynLayerId(2)), Distort(ModelId(7)), Layer(DynLayerId(3)), Layer(DynLayerId(9)), Distort(ModelId(6))]);
        assert!(effect_list([], None, None).is_empty());
        assert_eq!(super::Distort::CLOAK.site, DistortSite::Cloak);
    }
}

#[cfg(test)]
mod sky_base_tests {
    use super::sky_base_scale;

    #[test]
    fn rain_halves_the_sky_hat_base_colour() {
        assert_eq!(sky_base_scale(0, 0.0), 1.0);
        assert_eq!(sky_base_scale(1, 0.0), 1.0);
        assert_eq!(sky_base_scale(2, 0.0), 127.0 / 255.0);
        assert_eq!(sky_base_scale(2, 1.0), 1.0);
    }
}

#[cfg(test)]
mod split_tests {
    use super::split_viewport;

    #[test]
    fn split_layouts_follow_the_player_camera_setup() {
        assert_eq!(split_viewport(0, 0), Some([0.0, 0.0, 1.0, 1.0]));
        assert_eq!(split_viewport(0, 1), None);
        assert_eq!(split_viewport(1, 1), Some([0.5, 0.0, 0.5, 1.0]));
        assert_eq!(split_viewport(2, 1), Some([0.0, 0.5, 1.0, 0.5]));
        assert_eq!(split_viewport(3, 2), Some([0.0, 0.5, 0.5, 0.5]));
        assert_eq!(split_viewport(3, 3), Some([0.5, 0.5, 0.5, 0.5]));
        assert_eq!(split_viewport(2, 2), None);
    }
}

#[cfg(test)]
mod draw_level_tests {
    use super::{draw_level, texture_frame};

    /// FUN_00597958: (int)(rate · clock) mod the frame count; rate 0 stays on the first.
    #[test]
    fn an_animated_sign_steps_through_its_frames() {
        assert_eq!([0.0, 0.49, 0.5, 1.0, 1.5].map(|t| texture_frame(2.0, t, 3)), [0, 0, 1, 2, 0]);
        assert_eq!(texture_frame(0.0, 90.0, 4), 0);
    }

    /// A texture shows its thumbnail when its level count is below the level: from 24 m for 3 levels, 12 m for 2
    /// and 6 m for 1 (GU-111).
    #[test]
    fn thresholds_match_the_level_counts() {
        assert_eq!(draw_level(0.0), 0);
        assert_eq!(draw_level(-5.0), 0);
        assert_eq!(draw_level(23.9), 3);
        assert_eq!(draw_level(24.0), 4);
        assert_eq!(draw_level(11.9), 2);
        assert_eq!(draw_level(12.0), 3);
        assert_eq!(draw_level(5.9), 1);
        assert_eq!(draw_level(6.0), 2);
        assert_eq!(draw_level(1.0), 0);
    }

    #[test]
    fn objects_draw_whole_in_rank_order() {
        // Two batches of two slots: the trunk (slots 0, 1) and the leaves (2, 3) of two trees; the sky (4, 5).
        let batches = [(7, 0..2), (8, 2..4), (9, 4..6)];
        let instance = [10, 11, 20, 21, 30, 31];
        let order = |rank: [u32; 6]| super::object_order(&batches, |s| Some((rank[s as usize], instance[s as usize])));
        let sky = u32::MAX;
        assert_eq!(order([1, 0, 1, 0, sky, sky]), [(7, 1..2), (8, 3..4), (7, 0..1), (8, 2..3), (9, 4..6)]);
        // Unranked: by batch, as without an order. Undrawn slots are left out.
        assert_eq!(order([sky; 6]), batches);
        assert_eq!(super::object_order(&batches, |s| (s != 4 && s != 0).then_some((sky, 0))), [(7, 1..2), (8, 2..4), (9, 5..6)]);
    }

    #[test]
    fn riders_draw_after_their_bike() {
        use super::ModelId;
        // Cars 2 and 5 drawn in that order; riders 7 (car 5), 8 (car 2), 9 (car 4, not drawn in the step).
        let riders = [(7, ModelId(5)), (8, ModelId(2)), (9, ModelId(4))];
        assert_eq!(super::rider_order(&[2, 5], &riders), [(2, false), (8, true), (5, false), (7, true), (9, true)]);
        assert_eq!(super::rider_order(&[2, 5], &[]), [(2, false), (5, false)]);
    }

    #[test]
    fn the_distort_copy_spans_the_screen_once() {
        // The screen's corners land on the copy's (clip y up, t down), its centre on the copy's centre.
        assert_eq!(super::distort_copy_st([-1.0, 1.0], [0.0; 2], -0.045), [0.0, 0.0]);
        assert_eq!(super::distort_copy_st([1.0, -1.0], [0.0; 2], -0.045), [1.0, 1.0]);
        assert_eq!(super::distort_copy_st([0.0, 0.0], [0.0; 2], -0.045), [0.5, 0.5]);
        // A normal facing right moves the sample left by 0.5 · 0.045.
        let st = super::distort_copy_st([0.0, 0.0], [1.0, 0.0], -0.045);
        assert!((st[0] - (0.5 - 0.0225)).abs() < 1e-6 && st[1] == 0.5);
    }

    /// GU-194: TEX1 K −7.5 with one player (scratchpad 0x70000210 of a PCSX2 save: 0xFFFFFF88_00000120), so the second
    /// level starts 181 m away; −3.5 in split screen, from 11.3 m.
    #[test]
    fn the_detail_bias_keeps_textures_sharp_for_one_player() {
        assert_eq!((super::ps2_lod_offset(true), super::ps2_lod_offset(false)), (7.5, 3.5));
        assert_eq!((0xFFFFFF88_00000120u64 as i64 >> 32) as f32 / 16.0, -super::ps2_lod_offset(true));
    }

    #[test]
    fn the_stealth_rider_material_is_a_single_envmap_pass() {
        let p = super::rider_params(&crate::rider::stealth(super::Distort::CLOAK.second), super::STEALTH_FLAGS);
        assert_eq!((p.tint, p.texgen, p._pad[3]), ([0.4, 0.0, 0.2, 1.0], [0.5, 0.0, 0.0, 0.0], 128.0));
        assert_eq!(p.flags & (1 << 28 | 1 << 29 | 1 << 30 | 1 << 31), 1 << 28 | 1 << 29);
    }
}

#[cfg(test)]
mod pre_body_tests {
    use super::*;

    #[test]
    fn pre_body_window_draws_at_mem_42_alpha_0() {
        // GU-125: the first drawn car's pre-body brake block under the begin's basecolor 0x00FFFFFF: only mem 42.w
        // changes (rgb 0xFF either way), so the program-15 alpha is 0 and the normal blend leaves Cd.
        let p = MaterialParams { tint: [1.0, 1.0, 1.0, 1.0], flags: 1 | 1 << 2 | 1 << 9, ..Zeroable::zeroed() };
        let w = pre_body_params(p);
        assert_eq!(w.tint, [1.0, 1.0, 1.0, 0.0]);
        assert_eq!((w.flags, w.kind, w.base_color, w.texgen), (p.flags, p.kind, p.base_color, p.texgen));
    }
}

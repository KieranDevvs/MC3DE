//! Engine assets: loads the glTF files written by the .NET tooling (`mc3de gltf`) into plain
//! engine-side data. No GPU types here; the renderer uploads these.
//!
//! The tooling writes `extras.mc3` on two-layer materials (see `GltfExporter.cs`):
//! `{ kind: "window" | "detail", layerTexture, tint[4], layerScale[2] }`.

#[cfg(test)]
use crate::fs::OnDisk as _;
use anyhow::{Context, Result, bail};
use glam::{Mat4, Vec3};
use std::path::Path;

pub mod anim1;
pub mod cutscene;
pub mod bnd;
pub mod overlay;
pub mod packclip;
pub mod peds;
pub mod damage;
pub mod fogpack;
pub mod flash;
pub mod fs;
pub mod jobs;
pub mod mpeg2;
pub mod pss;
pub mod time;
pub mod glow;
pub mod gs;
pub mod vinyl;
pub mod paint;
pub mod plate;
pub mod occlude;
pub mod phys;
pub mod prop;
pub mod pvs;
pub mod reflector;
pub mod race;
pub mod reset;
pub mod rubberbanding;
pub mod roadgraph;
pub mod sidewalk;
pub mod skin;
pub mod traffic;
pub mod train;
pub mod tune;
pub mod unlock;

/// `gltf::import`, which reads the disk itself, through the engine's own files (`fs`).
fn import_glb(path: &Path) -> gltf::Result<(gltf::Document, Vec<gltf::buffer::Data>, Vec<gltf::image::Data>)> {
    #[cfg(not(target_arch = "wasm32"))]
    return gltf::import(overlay::resolve(path));
    #[cfg(target_arch = "wasm32")]
    gltf::import_slice(overlay::read(path).map_err(gltf::Error::Io)?)
}

/// One vertex as the renderer consumes it. `color` uses the PS2 scale (1.0 = neutral, may exceed 1).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    pub uv0: [f32; 2],
    pub uv1: [f32; 2],
    /// The carpaint morph input (`_DENT`, vu1.md program 13 +128): xyz = the dent vector bytes, w = the damage zone + 1
    /// (0: the vertex has no morph data).
    pub dent: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct TextureData {
    pub width: u32,
    pub height: u32,
    /// RGBA8, rows top to bottom.
    pub rgba: Vec<u8>,
    /// The PS2's own lower mip levels (level 1 first, each half the last), from the texture's `extras.mc3.mips`
    /// (F-05); empty when only level 0 was exported.
    pub mips: Vec<Vec<u8>>,
    /// Cities: the 16 × 16 RGBA thumbnail the game draws instead once the object's draw level passes
    /// `level_count` (`extras.mc3.thumb` / `levelCount`; GU-111, city.md "Streaming").
    pub thumb: Option<Vec<u8>>,
    /// Cities: the texture object's level count (+0x86) gating `thumb`.
    pub level_count: u8,
    /// Drawn by the renderer (a car's paint map, `paint::PaintTextures`): one level, a render target.
    pub target: bool,
}

/// How a material's optional second layer combines with the base (from shaderlib/city/*.shadert).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layer {
    /// Single texture.
    None,
    /// `city_window`: base + layer(uv1) * tint * base.a (additive through the base pass's alpha).
    Window { texture: usize, tint: [f32; 4] },
    /// Garage UV1 subtractive light map, with base alpha retained on the floor.
    GarageLightmap { texture: usize, floor: bool },
    /// The garage libraries' parked car (`garage_car_*`, GU-182, city.md "The parked car"): `texture` drawn through
    /// `texgen reflect`; `mode` 0 base + reflection by the base's alpha, 1 the reflection × 2 (chrome), 2 the
    /// reflection by its own alpha (glass), 3 the base opaque (rubber), 4 the base by its alpha, frame alpha kept.
    /// `lit`: the base takes the vertex's light factor (`uv1[0]`).
    GarageCar { texture: usize, mode: u8, lit: bool },
    /// `city_road`: base * (1 - layer(uv0 * scale).a) (alpha-only detail grain).
    Detail { texture: usize, scale: [f32; 2] },
    /// `water.shadert`: the base texture twice with scrolling UVs, blended over the scene (scene.wgsl `water`).
    Water,
    /// `city_specular`: base * tint.rgb plus the layer sampled by `texgen reflect` (VU `city_reflect_ci`), added
    /// at alpha * tint.a (scene.wgsl `specular`).
    Specular { texture: usize, tint: [f32; 4] },
    /// `carpaint` (vu1.md program 13): pass 1 the paint map (`__metalflake__`, texgen reflect, modulate2x), pass 2 the
    /// car's vinyl texture (`__decal__`, model UVs, modulate2x with the lit colour, normal blend by its alpha);
    /// `params` = (CarPaintEnvScale, FresnelMin, FresnelMax, FresnelScale). Without either texture the material
    /// draws its preview colour.
    CarPaint { paint: Option<usize>, vinyl: Option<usize>, params: [f32; 4] },
    /// A car part drawn by VU program 15 (`cpv_distort_vtx_dc`): one texture, coloured by the car's `lighting dir`
    /// rig × the material colour instead of a vertex colour (vu1.md program 15). `scale` = (rgb scale of the lit colour,
    /// alpha) from the template's first pass (`extras.mc3.litScale`; x < 0: `texcombine decal`, the texture alone).
    /// `texgen`: `aa_trim` / `carpaint_novinyl` (GU-12), which bind the paint map (`__metalflake__`) through VU program 6's
    /// `texgen reflect` (extras.mc3.texgen = (mem 53.x, scale, slide, ambient lift)): (s, t) = scale · (mem 53.x · clip.xy
    /// + the normal's clip xy) + slide, lit by the rig with its ambient raised to amb + (1 − amb) · lift.
    /// `tinted`: the instance colour is mem 42 (the draw's basecolor DAT_70000080 × the neutral instance colour), the
    /// rig's sum times it with its alpha (the racers' world icons, untextured `default.shadert` with `lighting dir`).
    /// `opaque`: the template's blend writes Cs whatever the alpha (`ps2blend 0 0 As Cs 0`, `extras.mc3.opaque`), so
    /// the texture and basecolor alpha are unused.
    /// `extra`: the passes after the first that the engine folds into the draw (R-11, `RigPasses`).
    Rig { scale: [f32; 4], morph: bool, texgen: Option<[f32; 4]>, tinted: bool, opaque: bool, extra: RigPasses },
    /// `ambient_body` (shader class 0x2E, `extras.mc3.kind` = basecolor): the base colour is the instance's
    /// `ambientBodyColor` parameters (FUN_003B8BD8), i.e. the instance colour; the model's other materials ignore it.
    BaseColor,
}

/// The later passes of a rig-lit car material that the engine draws with its first, in one fragment (R-11).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RigPasses {
    /// The template's first pass only.
    #[default]
    None,
    /// `car_window` (VU program 10, `specular2_dc`; vu1.md): pass 2 lays `__envmap__` over the glass at the texgen
    /// 1 · (mem 53.x · clip.xy + n_c.xy) + 0.5 (the template's texture matrix: scale 1, slide 0.5) with colour
    /// (127, 127, 127, 255 · clamp((n_c.w + 1) · mem 53.w, mem 53.y, mem 53.z)), normal blend. `params` =
    /// (`WinFresnelEnvScale`, `WinFresnelMin`, `WinFresnelMax`, `WinFresnelScale`) unhalved (`extras.mc3.fresnel`);
    /// mem 53.y / .z are their halves.
    Window { params: [f32; 4] },
    /// The base renderer's lit branch (VU program 1, 0x25C; vu1.md "Program 1", `extras.mc3.cpv`): the rig colour also
    /// takes the vertex colour, min(rig, 1) × (+128 bytes / 255) × mem 42 (`wheel_inner`, `wheel_floating_poly`, …).
    VertexColour,
    /// `carbon_fiber` (VU program 12, `carbon_fiber_dc`; vu1.md): pass 1 the texture at (UV · uv[0] − uv[1]) (mem 52,
    /// `extras.mc3.carbon`) writing Cs and its alpha; pass 2 `__specular__` at 0.5 · (0.2 · clip.xy + n_c.xy) + 0.5 ×
    /// (90, 90, 50) / 128 added by the frame alpha (Cs · Ad + Cd); pass 3 `__envmap__` at 0.5 · (0.8 · clip.xy + n_c.xy)
    /// + 0.5 × 127 / 128, normal blend with As = texel alpha × ⌊128 · clamp(n_c.w + 1, 0.1, 0.8)⌋ / 128.
    Carbon { uv: [f32; 2] },
    /// `masked_chrome` (VU program 7 twice; vu1.md "`masked_chrome`"): pass 1 writes texture %0's alpha only, pass 2
    /// draws `__envmap__` through program 7's texgen (mem 53.x · clip.xy + n_c.xy through the matrix: `texgen` = (mem
    /// 53.x, scale, slide, ambient lift), `extras.mc3.masked`) × the chrome colour (program 7: no rig; the rims'
    /// `more_chrome_wheel`, program 17: the lifted rig), blended by that frame alpha. `specular`: pass 2 lays
    /// `__specular__`, the map's reduced copy, instead (`extras.mc3.maskedMap`, the rims' second layer). `lit`: pass 2
    /// colours with the lifted rig though the material is not rim chrome (`sprocket`, program 6;
    /// `extras.mc3.maskedLit`). `overlay`: the rims' `tex_overlay_chrome_wheel_hi_lod` (`extras.mc3.rimOverlay`): pass 1
    /// is the opaque chrome of the map (program 17), pass 2 the base texture × the rim colour × 128 / 255 (program 1's
    /// unlit branch under `modulate`, the inherited `basecolor`), normal-blended by its alpha, rgb only.
    Masked { texgen: [f32; 4], specular: bool, lit: bool, overlay: bool },
    /// `brake_caliper`: pass 1 the base renderer's lit branch as `VertexColour`, written opaque (`ps2blend 0 0 As Cs`)
    /// with its alpha; pass 2 (program 6, `lighting none`, `texture %1` = `fx_rider_vinyl_dot`, `modulate`, basecolor
    /// 255) adds the texture `dot` at 3 · (0.8 · clip.xy + n_c.xy) + 0.5 by that alpha (`ps2blend Cs 0 Ad Cd`).
    Caliper { dot: usize },
    /// The rims' `default_shiny_rim(_no_alpha)` (VU program 11, `texgen_fresnel_dc`; class draw FUN_003BB378, mem 53 =
    /// (0.8, 0.2, 0.8, 1)): pass 1 the rig-lit texture, pass 2 the map (`__specular__` when `specular`) at 0.5 · (0.8 ·
    /// clip.xy + n_c.xy) + 0.5 × (1, 1, 1, F) × mem 42. `no_alpha` false (`extras.mc3.shiny` = "add"): basecolor 64
    /// under `modulate`, the map × 32 / 128 added by pass 1's frame alpha (`ps2blend Cs 0 Ad Cd`); true ("blend"):
    /// basecolor 255, the map laid over by its alpha × ⌊128 · F⌋ / 128 (`ps2blend Cs Cd As Cd`).
    /// `texture`: the novelty pumpkin head's `default_shiny`, whose pass 2 lays a texture (`fx_rider_vinyl_dot`,
    /// `extras.mc3.shinyTexture`) at the same texgen in place of the map.
    Shiny { no_alpha: bool, specular: bool, texture: Option<usize> },
    /// `carpaint_novinyl`'s pass 2 (GU-12; program 7 `noise_cn_pointlight_dc`, `lighting none`, the second layer's
    /// `__envmap__` through pass 1's texgen, `modulate2x`, basecolor 255, normal blend): the map × 255 / 128 laid over
    /// pass 1 by its alpha × ⌊128 · F⌋ / 128, F = clamp((n_c.w + 1) · 0.99, 0.2, 0.9) (mem 53 = the class's registry
    /// defaults, FUN_003B6EA8; `extras.mc3.paintFresnel`; `envmap::paint_fresnel`).
    PaintFresnel,
    /// `rubber`'s pass 2 (GU-172; class draw FUN_003B81B0, mem 53 = (0, 0.8, 1, 1); program 7, `lighting none`,
    /// `texgen reflect` scale / slide 0.5, `modulate`, basecolor 127 127 127 255, normal blend): the map (`__specular__`
    /// when `specular`) × 63 / 128 laid over pass 1 by its alpha × ⌊128 · clamp(n_c.w + 1, 0.8, 1)⌋ / 128
    /// (`extras.mc3.rubber`; `envmap::rubber_pass`).
    Rubber { specular: bool },
    /// The tyres' pass 2 (`tire.shadert`, class 0x1F, draw FUN_003BF000; program 10, mem 52 = (127, 127, 127, 0), mem 53.x
    /// = 0.1): `__specular__` at s · (0.1 · clip.xy + n_c.xy) + 0.5 (s = 0.5 × the view's factor) × 127 / 128, added by
    /// the tyre texel's alpha (ALPHA 0x58) over pass 1, the opaque rig-lit texture (`extras.mc3.tyre`;
    /// `envmap::tyre_pass`).
    Tyre,
    /// The emissive lights' program 10 pass 2 (GU-172; `extras.mc3.emissive`): texture 1 (`__envmap__`) at 0.5 · (0.8 ·
    /// clip.xy + n_c.xy) + 0.5 × 127 / 128, normal-blended by its alpha × ⌊255 · clamp(n_c.w + 1, 0.2, 0.8)⌋ / 128
    /// (`envmap::emissive_alpha`).
    Emissive,
    /// `colored_glass`'s pass 2 (GU-172; `extras.mc3.glassMap`): `__envmap__` at 0.5 · (0.9 · clip.xy + n_c.xy) + 0.5
    /// × 1, normal-blended by its alpha × ⌊128 · clamp((n_c.w + 1) · 1.5, 0.123, 1)⌋ / 128 (`envmap::glass_alpha`).
    GlassMap,
}

#[derive(Clone, Debug)]
pub struct Material {
    pub name: String,
    pub base: Option<usize>,
    pub base_color: [f32; 4],
    pub layer: Layer,
    /// Light-card UV scroll: uv0 += (frac(u * t), frac(v * t)), t the game clock in seconds (`CityMaterials.CardScroll`).
    pub uv_scroll: [f32; 2],
    pub city: Option<CityMotion>,
    /// A `.shadert` pass's texture matrix (FUN_002AF440) with both slides on the game clock t: uv = scale · uv0 +
    /// frac(speed · t + offset), as [scale u, v, speed u, v, offset u, v]. (A scale without a slide is about the
    /// texture's centre instead: offset 0.5 − scale / 2.)
    pub tex_matrix: Option<[f32; 6]>,
    /// The runtime texture slot the material's template binds (`extras.mc3.slot`, e.g. `__licenseplate__`): the
    /// engine replaces its preview colour with the car's own image (`plate::car_plate`).
    pub slot: Option<String>,
    /// Cars: the shader instances' first-pass render states (`extras.mc3.states`, `gs::RenderState`).
    pub states: Vec<(u8, u32)>,
    /// The pass its states resolve to over the drawing renderer's (`Scene::resolve_material_states`); the renderer
    /// draws the material's primitives of a `Pass::Default` instance there.
    pub pass: Option<Pass>,
    /// Cars: the pass its states resolve to when a carpaint precedes it in the car's pass-0x100 walk, over the states
    /// carpaint's draw leaves behind (`gs::CARS_AFTER_CARPAINT`: its ATST ALWAYS; GU-126). The renderer takes it per
    /// batch from the car's draw order (`mc3_render` `after_carpaint`).
    pub pass_after_carpaint: Option<Pass>,
    /// Cars: the model draw sweep that draws it (`extras.mc3.sweep`: its shader's draw bucket, instance +4 bits 7..11;
    /// FUN_002A98C8 draws a material only in the sweep of its bucket). Body sweeps 0..4 draw in the game's pass 0x100
    /// (FUN_00304278), the glass sweeps 5 / 6 in pass 0x400 (FUN_003033E8); models.md "Car draw sweeps".
    pub sweep: Option<u8>,
    /// Back faces culled: a swept material whose resolved state has cull 2 (the sweeps' cull back,
    /// `gs::RenderState::CARS`; `Scene::resolve_material_states`).
    pub cull: bool,
    /// Cars: a wheel rim's chrome (`extras.mc3.rim`, R-13): its colour and ambient lift are the car's
    /// `rim_chrome_color_r..a` (the carcfg's `RimChromecolor`, written each frame by the car update FUN_002FC880).
    pub rim: bool,
    /// Cars: a wheel rim's `davin_speed_reflector_insert` (`extras.mc3.rimInsert`, R-13): its `basecolor` is the car's
    /// `rim_insert_color_r..a` (the carcfg's `RimInsertColor`, written each frame by FUN_002FC880 through FUN_002F7D90).
    pub rim_insert: bool,
    /// Cars: the brake's shader class (`extras.mc3.brake`, GU-169).
    pub brake: Option<BrakeShader>,
    /// Riders: the shader class and its two passes (`extras.mc3.riderClass` …, F-19).
    pub rider: Option<RiderPasses>,
    /// `.type` models: a pass of VU program 15 (`cpv_distort_vtx_dc`; `extras.mc3.vu15`, GU-125), which reads no vertex
    /// colour: colour ftoi0(min(rig, 1) × mem 42), alpha ftoi0(mem 42.w) (vu1.md program 15). The value is mem 42 in
    /// PS2 units (1 = 0x80) before the instance colour (`ambient_body`: the texcombine factor 128 / 255, the paint
    /// coming in as the instance colour; `ambient_emissive_brakelight` the renderer's 0x80FFFFFF; the `noHDR` undercar
    /// (1, 1, 1, 0)).
    pub vu15: Option<[f32; 4]>,
    /// A program-15 material drawn before its shell's first `ambient_body` / `emissive_headlight` with no `basecolor` of
    /// its own (`extras.mc3.preBody`, GU-125): on the first car the traffic draw draws it sees the begin's basecolor
    /// 0x00FFFFFF, mem 42 alpha 0 (models.md "Material render states").
    pub pre_body: bool,
    /// Cars: which of the car's light levels its class setup reads each draw (`extras.mc3.light`, GU-172).
    pub light: Option<LightLens>,
}

/// A car material whose shader class re-lights it from the car's light levels in its draw setup (GU-172; vu1.md "The
/// emissive lights' lit state"): the setup lerps the rig ambient toward 1 by a lift (FUN_002AE1D0) and writes `basecolor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightLens {
    /// `emissive_headlight` (FUN_003C2200).
    Headlight,
    /// `emissive_taillight` / `player_taillight` (FUN_003C0980).
    Taillight,
    /// `emissive_brakelight` / `player_brakelight` (FUN_003C15F0).
    Brakelight,
    /// `emissive_reverselight` / `player_reverselight` (FUN_003C0FA0).
    Reverselight,
    /// `emissive_thirdbrakelight` / `player_third_brakelight` (FUN_003C1E28).
    ThirdBrake,
    /// `colored_glass` with the light mode 1 / 2 at +0x40 (FUN_003B73B8).
    GlassHeadlight,
    GlassBrakelight,
    /// `chrome headlight` (+0x55, FUN_003BC230).
    ChromeHeadlight,
    /// `emissive_coplight_pass1` with no side (FUN_003C2AF0) and `emissive_coplight_pass2` (FUN_003C2ED8).
    Coplight,
    /// `emissive_coplight_pass1 left` / `right`.
    CoplightLeft,
    CoplightRight,
}

#[cfg(test)]
mod light_tests {
    use super::{LightLens, LightLevels};

    #[test]
    fn light_lenses_follow_the_class_setups() {
        let off = LightLevels { colour: [1.0, 0.95, 0.8, 1.0], ..Default::default() };
        let on = LightLevels { head: 1.0, tail: 1.0, brake: 1.0, reverse: 1.0, ..off };
        let b = |x: i32| x as f32 / 128.0;
        // Off: the values the exporter writes from the pack's registry.
        assert_eq!(LightLens::Headlight.state(&off, [0.0; 4]), ([b(255), b(255), b(255), 0.0], 0.0));
        assert_eq!(LightLens::Brakelight.state(&off, [0.0; 4]), ([b(127), b(127), b(127), 1.0], 0.0));
        assert_eq!(LightLens::Taillight.state(&off, [0.0; 4]), ([b(255), b(255), b(255), 1.0], 0.0));
        // On: FUN_003C2200's lerp to the headlight colour with alpha (255 + 1) >> 1; the tail and the third brake lift half.
        assert_eq!(LightLens::Headlight.state(&on, [0.0; 4]), ([b(255), b(242), b(204), 1.0], 1.0));
        assert_eq!(LightLens::Taillight.state(&on, [0.0; 4]).1, 0.5);
        assert_eq!(LightLens::Brakelight.state(&on, [0.0; 4]), ([b(255), b(255), b(255), 1.0], 1.0));
        assert_eq!(LightLens::Brakelight.state(&LightLevels { brake: 0.0, ..on }, [0.0; 4]), ([b(191), b(191), b(191), 1.0], 0.5));
        assert_eq!(LightLens::ThirdBrake.state(&on, [0.0; 4]), ([b(191), b(191), b(191), 1.0], 0.5));
        // The glass keeps its own colour: mode 1 reads the headlight level, mode 2 both.
        let own = [b(127), b(5), b(5), b(63)];
        assert_eq!(LightLens::GlassHeadlight.state(&on, own), (own, 0.5));
        assert_eq!(LightLens::GlassBrakelight.state(&on, own), (own, 1.0));
        assert_eq!(LightLens::ChromeHeadlight.state(&off, own), (own, 0.0));
        // The cop lenses: the switch, or their side's flash level.
        let cop = LightLevels { cop: 1.0, flash: (1.0, 0.0), ..off };
        assert_eq!(LightLens::Coplight.state(&cop, own), ([b(255), b(255), b(255), 1.0], 1.0));
        assert_eq!(LightLens::CoplightLeft.state(&cop, own).1, 1.0);
        assert_eq!(LightLens::CoplightRight.state(&cop, own), ([b(127), b(127), b(127), 1.0], 0.0));
    }
}

/// The car's light levels as its update FUN_002FC880 writes them into the shader registry.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LightLevels {
    /// `headlights_on` / `coloredglass_headlightval` = max(+0x1C4, +0x144) (FUN_002F77F0).
    pub head: f32,
    /// `tlights_on` / `taillight_lights_on` = +0x1C4 (FUN_002F77B0).
    pub tail: f32,
    /// `blights_on` / `thirdbrake_on` / `coloredglass_brakelightval` = +0x148 (FUN_002F7758).
    pub brake: f32,
    /// `reverselight_lights_on` = +0x14C (FUN_002F7730).
    pub reverse: f32,
    /// `coplights1_on` / `coplights2_on` = the cop lights' switch, lights +0x34 (FUN_002F7660).
    pub cop: f32,
    /// `CoplightLFlasher` / `CoplightRFlasher` = lights +0x38 (FUN_002F76B8, index +0x94) / +0x3C (FUN_002F76E0,
    /// +0x92). Inference: which index is the left's follows the name block at 0x64B30E (…RFlasher, …LFlasher) and the
    /// levels' own use (`glow_lflasher%d` by +0x38).
    pub flash: (f32, f32),
    /// DAT_006D4C60, the headlight colour: DAT_006D4C50 with xenon headlights, else DAT_006D4C40 (0x2FCCDC).
    pub colour: [f32; 4],
}

impl LightLens {
    /// The pass-1 mem 42 (in PS2 units, 1 = 0x80) and the ambient lift at `levels`; `own` is the installed one (the
    /// colour of the glass and the chrome).
    pub fn state(self, levels: &LightLevels, own: [f32; 4]) -> ([f32; 4], f32) {
        let byte = |x: f32| ((x * 255.0) as i32 & 0xFF) as f32 / 128.0;
        let grey = |f: f32| [byte(f * 0.5 + 0.5); 3];
        let with = |c: [f32; 3], a: f32| [c[0], c[1], c[2], a];
        match self {
            LightLens::Headlight => {
                let h = levels.head;
                let c: [f32; 3] = std::array::from_fn(|i| byte(1.0 + (levels.colour[i] - 1.0) * h));
                (with(c, (((levels.colour[3] * h * 255.0) as i32 + 1) >> 1) as f32 / 128.0), h)
            }
            LightLens::Taillight => ([255.0 / 128.0, 255.0 / 128.0, 255.0 / 128.0, 1.0], 0.5 * levels.tail),
            LightLens::Brakelight => {
                let f = 0.5 * levels.tail + 0.5 * levels.brake;
                (with(grey(f), 1.0), f)
            }
            LightLens::Reverselight => (with(grey(levels.reverse), 1.0), levels.reverse),
            LightLens::Coplight => (with(grey(levels.cop), 1.0), levels.cop),
            LightLens::CoplightLeft => (with(grey(levels.flash.0), 1.0), levels.flash.0),
            LightLens::CoplightRight => (with(grey(levels.flash.1), 1.0), levels.flash.1),
            LightLens::ThirdBrake => {
                let f = 0.5 * levels.brake;
                (with(grey(f), 1.0), f)
            }
            LightLens::GlassHeadlight => (own, 0.5 * levels.head),
            LightLens::GlassBrakelight => (own, 0.5 * levels.head + 0.5 * levels.brake),
            LightLens::ChromeHeadlight => {
                let c: [f32; 3] = std::array::from_fn(|i| {
                    let o = own[i] * 128.0 / 255.0;
                    byte(o + (levels.colour[i] - o) * levels.head)
                });
                (with(c, own[3]), levels.head)
            }
        }
    }
}

/// A `rider.ppf` shader instance's class and passes (RiderGltf; vu1.md "`skinned_fresnel` (program 9) and the rider
/// shader classes"), with the inputs the class draws take at run time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RiderPasses {
    /// The class id (instance +4 low 7 bits): 0x31 skin … 0x3B cloth_detailmap, 1 the base class.
    pub class: u8,
    /// The class of the batch drawn before the material's first (0: none), whose mem 53 the base class inherits.
    pub prev_class: u8,
    /// Each pass's stored basecolor (state 8, alpha already halved), when the pass has one.
    pub base1: Option<[u8; 4]>,
    pub base2: Option<[u8; 4]>,
    /// Each pass's GS ALPHA word (state 3); `blend2` none for a single-pass template.
    pub blend1: u32,
    pub blend2: Option<u32>,
    /// The second layer's texture: an embedded image, or a runtime slot by name (`__envmap__`, `__specular__`).
    pub second: Option<usize>,
    pub second_slot: Option<String>,
    /// The rider record's floats from +0x10 (`packclip::read_rider_record`), set by the engine.
    pub record: Option<[f32; 44]>,
    /// The car's body chrome colour (`rider_chrome`'s GS colour and ambient lift), set by the engine.
    pub chrome: Option<[f32; 4]>,
    /// Each pass's `texcombine modulate2x` (the template's), set by the engine.
    pub modulate2x: [bool; 2],
}

/// `brake.ppf`'s shader classes the car colours while it drives (car-definition.md "Brake discs and calipers").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrakeShader {
    /// `brake_caliper` (class 0x13, draw FUN_003B94E8): `basecolor` = the car's caliper colour.
    Caliper,
    /// `brake_rotor` (class 0x14, draw FUN_003B9848): `basecolor` and ambient lift by `brakeTemp`.
    Rotor,
    /// `bike_brake_rotor` (draw FUN_003B9E40): the same with another hot colour, and a third pass, the texture over
    /// the chrome by its alpha × `brakeTemp`.
    BikeRotor,
}

impl BrakeShader {
    /// The disc's `basecolor` (rgb) and ambient lift at brake temperature `t` (0..1): white to (1, 0.6, 0.5) at 0.5,
    /// then to (1, 0.8, 0.6) on a car and (1, 1, 0.4) on a bike; the lift is t².
    pub fn glow(self, t: f32) -> ([f32; 3], f32) {
        let hot = if self == BrakeShader::BikeRotor { [1.0, 1.0, 0.4] } else { [1.0, 0.8, 0.6] };
        let (a, b, k): ([f32; 3], [f32; 3], f32) = if t <= 0.5 { ([1.0; 3], [1.0, 0.6, 0.5], t / 0.5) } else { ([1.0, 0.6, 0.5], hot, (t - 0.5) / 0.5) };
        (std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k), t * t)
    }
}

#[derive(Clone, Debug)]
pub struct Primitive {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub material: usize,
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub name: String,
    pub primitives: Vec<Primitive>,
}

/// The depth states `ctf_flag` is drawn under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlagDepth {
    /// The flag and base columns (FUN_003CA320): the defaults, z test 2 and z write.
    Column,
    /// The world icons (FUN_002FF480): no z write, z test 2.
    Icon,
    /// The same with z test 1 (the icon transparency option).
    IconAlways,
}

/// GS render pass of a placed part (city: from the mesh slot; see `CityPass` in the .NET tooling).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pass {
    /// Non-city models: alpha test 0x37 + normal blending.
    #[default]
    Default,
    /// Pass 0x2 (mesh slot +0x18): opaque, As written, z write (the roads and ground).
    Opaque,
    /// Pass 0x4 (mesh slot +0x1C): additive Cs*As + Cd, no z write; drawn into phase 4's reflection target (the
    /// reflected objects: the lamps' and signs' mirrored glows).
    Additive,
    /// Additive Cs*As + Cd with back faces culled, z write and rgb only (`checkpoint_arrow.shadert` pass 2: `cull
    /// back`, `colorwrite rgb`, no `depthwrite` so the defaults' 1).
    AdditiveCulled,
    /// Pass 0x8 (mesh slots +0x14 and +0x20): opaque, blending off, frame alpha 0 (the buildings, signs, markings).
    Decal,
    /// Pass 0x40: normal blend, alpha test GREATER 0x37, failing texels write colour but not depth (foliage).
    Blend,
    /// The city's sky hat: drawn first, centred on the camera, no depth write, no fog.
    Sky,
    /// The sky hat's second mesh (FUN_0025C1E8 with param_5 = 0): drawn only into the car environment map
    /// (`__envmap__`, FUN_00562F68; vu1.md "The environment map"), never in the main view.
    SkyReflect,
    /// Normal blending with alpha test GREATER 0 (`road_reflector.shadert`: alpharef 0), drawn after the city.
    Translucent,
    /// City prop libraries (FUN_0038BE98, passes 2 / 4 / 0x40): normal blend, alpha test GREATER AREF 0x2D, fog.
    /// `Prop` is a type with the `alpha` flag (pass 0x40, after the city's blend slot).
    Prop,
    /// A prop type with the `reflect` flag (pass 4): drawn with the city's additive slot in phase 4, into the
    /// reflection target when the phase has one (the garages' mirrored rooms).
    PropReflect,
    /// A prop type with the `ground` flag (pass 2): drawn in the city's opaque phase (the garages' floors).
    PropGround,
    /// Prop flare cards (light cards, smoke, fire; shader class 0x13 `city_flarebg`): normal blend, no depth write.
    /// By their prop type's lod flags (FUN_00396DA8): none → pass 0x20, `alpha` → 0x40 (`CardAlpha`), `reflect` /
    /// `ground` → 4 / 2 (`CardReflect`).
    Card,
    CardAlpha,
    CardReflect,
    /// Train cars (`train.shadert`): the diffuse where its alpha passes GREATER 5, the 22,22,22 base pass elsewhere.
    Train,
    /// `ambient_body` primitives of opaque nodes (`Layer::BaseColor`; the renderer moves them here): alpha test
    /// always, (Cd − Cs)·As + Cs with As = the texture alpha × the base colour's alpha (the traffic fade, GU-115),
    /// z write; drawn right after the opaque step.
    BaseColor,
    /// City props without lod flags (game pass 0x20): (Cd − Cs)·As + Cs with the inverted distance fade as the base
    /// alpha (0 = opaque), alpha test ALWAYS, z write, fog (FUN_0038BE98's branch 0x38C2A4, GU-124).
    PropDefault,
    /// Props whose material is a class-2 template (GU-183: hdr_object, doublesided, double_sided_hdr_object), in pass
    /// 0x20: the template's normal blend, alpha test GREATER 22 of 128 and own base colour, so no distance fade.
    PropTemplate,
    /// The same in pass 0x40 (props with `alpha`).
    PropTemplateAlpha,
    /// City water (`water.shadert`): its passes set the defaults state with normal blending (alpha test NOTEQUAL 0,
    /// failing texels discarded, z write, fog), drawn after the opaque pass.
    Water,
    /// City road reflectors (`shaderlib/city/road_reflector.shadert`): blend Cs (overwrite), alpha test ALWAYS, in the
    /// decal slot (pass 0x8), so z write; `colorwrite rgba`, so As written; fog on.
    Overwrite,
    /// City class-2 template materials (hdr_object / doublesided / double_sided_hdr_object) by mesh slot: their
    /// states (normal blend, alpha test GREATER 22 of 128, failing texels discarded) over the slot's (city.md
    /// "Class-2 templates"). Opaque slot: blend, z write.
    TemplateOpaque,
    /// Additive slot: blend, no z write.
    TemplateAdditive,
    /// Decal slot, doublesided: ABE off (no blend), alpha test, z write.
    TemplateDecal,
    /// Decal slot, hdr_object (alphablend 1): blend, z write.
    TemplateDecalBlend,
    /// Blend slot: the slot's pass / fail pair (AFAIL RGB only) with AREF 22 instead of 102.
    TemplateBlend,
    /// city_window_cutout (opaque / blend slots): (Cd − Cs)·As + Cs, z write where As < 125 / 128, colour only elsewhere.
    TemplateCutout,
    /// The racers' world icons (FUN_002FF480, race.md "World icons"): Cs·As + Cd (ALPHA 0x48), no z write
    /// (FUN_0052EE80(0)), no fog (FUN_0052EE00(0)), depth tested (ZTST 2: the icon transparency option off).
    Icon,
    /// As `Icon` with ZTST 1 (always): the icon transparency option on, the icons seen through the city.
    IconAlways,
    /// `flag_icon.shadert` (`ctf_flag`), pass 0..3, unfogged: normal blend with the alpha written, Cd·As + Cd, normal
    /// blend colour only, the alpha alone.
    Flag(FlagDepth, u8),
    /// The race draw's immediate-mode models (the pickups' `hud_powerup`, FUN_00553D70): normal blend (ALPHA 0x44),
    /// z write (FUN_0052EE80(1)), z test 2, no fog (FUN_0052EE00(0)), unlit (FUN_0052E8A0(0)), alpha test on with the
    /// player draw's ATST 7 / 5 and AREF 0 (GU-101): texels with alpha above 0 pass.
    Unfogged,
    /// `.type` materials (`gs::RenderState::pass`): normal blend, texels with As = 0 discarded (alpha test GREATER /
    /// NOTEQUAL 0; a failing texel's AFAIL colour write blends with As = 0 and changes nothing), z write.
    TypeBlend,
    /// As `TypeBlend` without z write (`ambient_shadow`: `depthwrite 0`).
    TypeBlendNoZ,
    /// Normal blend, alpha test ALWAYS, z write (`emissive_*`, `default`, `train_shadow`).
    TypeBlendAlways,
    /// As `TypeBlendAlways` without z write (`ambient_shadow` in the traffic pass 0x20, ATST ALWAYS from its begin).
    TypeBlendAlwaysNoZ,
    /// Blend Cs (overwrite), alpha test GREATER 2 / 128 (`alpharef 5`), failing texels discarded, no culling, z write
    /// (`train_people`).
    TypeCutout,
    /// As `TypeCutout` with back faces culled and failing texels writing depth only (AFAIL ZB_ONLY: `train_inside`).
    TypeCutoutDepth,
    /// Blend Cs (or blending off), texels with As = 0 discarded, z write (`aa_trim`, `aa_chrome`).
    TypeSource,
    /// Cs with alpha test ALWAYS (`black_matte`, `chrome`, …): the opaque pipeline, drawn in the model's material
    /// order with its other materials.
    TypeOpaque,
    /// city_window_cutout in the blend slot (`TemplateCutout`'s states, drawn among the blend slot's meshes).
    TemplateCutoutBlend,
    /// city_window_cutout in the decal slot: alphablend 0 (the slot's), Cs; depth written where As < 125 / 128.
    TemplateCutoutDecal,
    /// The marker draw (FUN_003CB6E8: the defaults, fog off): `cp_flarebg` / `cp_flaretop` (normal blend, alphafunc
    /// less 0 → every texel fails, failalpha rgbaonly): blended without depth, unfogged.
    MarkerFlare,
    /// `checkpoint_arrow` pass 1 (`blendset add`: Cs + Cd, alphafunc always, cull none): z write, unfogged.
    MarkerAdd,
    /// `checkpoint_arrow` pass 2 (`ps2blend Cs 0 As Cd`: Cs·As + Cd, cull back, colorwrite rgb): z write, unfogged.
    MarkerStripe,
    /// Normal blend, alpha test GEQUAL 16 / 128 (`alpharef 32`); failing texels blend without depth (AFAIL FB_ONLY:
    /// `lit_textured`).
    TypeBlendGequal,
}

#[derive(Clone, Debug, Default)]
pub struct Instance {
    pub pass: Pass,
    pub mesh: usize,
    pub transform: Mat4,
    /// glTF node name (the tooling writes the source path, e.g. "resources/vehicle/tire.ppf#40").
    pub name: String,
    /// Cars: the LOD level of the part (`extras.mc3.lod`: 0 high, 1 med, 2 low); None = every level (wheels).
    pub lod: Option<u8>,
    /// Cars: a rim part's look (`extras.mc3.rimLook`): 0 the level-0 mesh, 1..3 the level-1 mesh with its spin-blur
    /// textures `_m`, `_m_b1`, `_m_b2` (GU-112); one look is drawn per wheel.
    pub rim_look: u8,
    /// Cars: the body-part slots on the part's node path (`extras.mc3.parts`: `.carcfg` key, part index); drawn only
    /// when the car's config selects every one (customisation.md "Body parts"). Empty: always drawn.
    pub parts: Vec<(String, u8)>,
    /// Cities: the game's draw bounding sphere (world centre, radius; `extras.mc3.sphere`, GU-111), from which the
    /// draw level that picks texture thumbnails is measured.
    pub sphere: Option<[f32; 4]>,
    /// Cities: the part's object in the city's potentially-visible set (`extras.mc3.pvs`: kind 0 instance / 1
    /// placement, its index in the PVS's arrays; `pvs::CityPvs`, R-06). None: not a PVS object (the sky, props).
    pub pvs: Option<(u8, u32)>,
    /// Cities: the object's mesh slot +0x14, which the car environment map draws (`extras.mc3.reflected`, GU-126).
    pub reflected: bool,
    /// `.type` parts: the material template's first-pass render states (`extras.mc3.states`: [id, value] pairs as the
    /// template parser FUN_002B0AC0 compiles them; `gs::RenderState`). Empty: none exported.
    pub states: Vec<(u8, u32)>,
    /// Cars: the skeleton bone the part is drawn with (`extras.mc3.bone`; `Scene::skeleton`, R-19). None: the car's
    /// body frame (wheels, brakes and parts not bound to a bone).
    pub bone: Option<u16>,
}

/// A car's bone writer tables (`extras.mc3.boneRig`, CarDefinition.ReadBoneRig; car-definition.md "Other bone
/// writers"). Bone indices are skeleton indices, −1 none; matrices are rows x, y, z then the position.
#[derive(Clone, Debug, Default)]
pub struct BoneRig {
    /// FUN_002FC288's exhaust tips: (rear bumper, outlet, bone, rest position +0xE8, bone data corners +0x18 / +0x24).
    pub tips: Vec<(u8, u8, i32, [f32; 3], [f32; 3], [f32; 3])>,
    /// FUN_002FA328's kit roots (+0x2CDC) and valves (+0x2D3C) with the valves' matrices (+0x31C0), by kit.
    pub blowers: Vec<i32>,
    pub valves: Vec<i32>,
    pub valve_rest: Vec<[f32; 12]>,
    /// FUN_002FA600's trunk bone (+0x2D9C).
    pub trunk: i32,
    /// FUN_002FBA60's pop-up headlight bones (+0x2DD4) and raised angle (+0x3640).
    pub popups: Vec<i32>,
    pub popup_angle: f32,
    /// FUN_002FBBB0's aero parts: (index 0..4, bone, turn +0x36A0, raised position +0x36DC, rest matrix +0x3720).
    pub aero: Vec<(u8, i32, [f32; 3], [f32; 3], [f32; 12])>,
    /// FUN_002FC628's side exhaust bones (+0x2F54), by ExhaustSide.
    pub side_exhausts: Vec<i32>,
    /// Render object +0x131 (`vp_slr_mclaren_04` only): FUN_002FBBB0 raises the aero part halfway unless braking.
    pub half_raise: bool,
    /// The bikes' bones (−1 elsewhere, car-definition.md "Bikes"): FUN_002FC880's neon shadow (M+0x2DA0, also set on
    /// some cars) and FUN_002FD818's handlebars (M+0x2DAC).
    pub neon_shadow: i32,
    pub handlebars: i32,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub textures: Vec<TextureData>,
    pub instances: Vec<Instance>,
    /// Cars: the placement shift along the local z (`extras.mc3.spawnShift`, FUN_0051B618; GltfExporter.cs).
    pub spawn_shift: Option<f32>,
    /// Cars: the drop shadow quad's triangles (`extras.mc3.dropShadow`: `neonglow.mesh`), each corner x, y, z, u, v in
    /// the shadow bone's space.
    pub drop_shadow: Vec<[[f32; 5]; 3]>,
    /// Cars: the driving-rumble scale, low and high top-speed fractions (`extras.mc3.drivingRumble`, pack root
    /// +0x30; CarDefinition.cs, camera.md "camFX").
    pub driving_rumble: Option<[f32; 3]>,
    /// Cars: the impact shake's duration min, amplitude min, duration max and amplitude max (`extras.mc3.impactShake`,
    /// the pack's vehCamShake +0x1C / +0x18 / +0x24 / +0x20; damage.md "Jolt").
    pub impact_shake: Option<[f32; 4]>,
    /// Cities: the resident root's bounds (+0x238 min, +0x244 max; `extras.mc3.cityBounds`), the HUD map rectangle
    /// for Tokyo (FUN_002580B0).
    pub city_bounds: Option<[f32; 6]>,
    /// Cars: the LOD rule (`extras.mc3.lodRule`): switch distances D0..D3, lodgroup centre (x, y, z), radius
    /// (car-definition.md "LOD selection").
    pub lod_rule: Option<[f32; 8]>,
    /// Cars: body parts without a mesh (`extras.mc3.emptyParts`): config key, index, node name.
    pub empty_parts: Vec<(String, u8, String)>,
    /// Cars: the exhaust outlet tags (`extras.mc3.exhaust`: `carexhaust<k>` / `b<n>_exhaust<k>` → rows x, y, z and
    /// position in car space; particles.md "Car exhaust effect").
    pub exhaust: Vec<(String, [f32; 12])>,
    /// Cars: FUN_002ED808's outlet rule inputs (`extras.mc3.exhaustRule`): variant count (model +0x3194), side-exhaust
    /// flag (+0x3198), then the 16 side list counts (+0x1710).
    pub exhaust_rule: Option<Vec<i32>>,
    /// Cars: the camera volumes (`extras.mc3.cameraVolumes`, model +0x3888): each record's kind and planes (n.x, n.y,
    /// n.z, d; inside when n · p ≥ d for all), and the pop-up headlight entry bound to kind 12 (`popupBound`;
    /// customisation.md "Camera volumes").
    pub camera_volumes: Vec<(u32, Vec<[f32; 4]>)>,
    pub popup_bound: Option<u8>,
    /// Cars: the wheel bone positions the volume kinds 18..21 gate (`extras.mc3.volumeWheels`: `whl_l0`, `whl_l1`,
    /// `whl_r0`, `whl_r1`, model +0x3824 / +0x3828 / +0x3844 / +0x3848).
    pub volume_wheels: Vec<Option<[f32; 3]>>,
    /// Cars: the skeleton (`extras.mc3.skeleton`): each bone's parent (−1 the root) and rest local matrix (rows x, y, z,
    /// position; car-definition.md "Skeleton").
    pub skeleton: Vec<(i32, [f32; 12])>,
    /// Cars: the bone writers' tables (`extras.mc3.boneRig`).
    pub bone_rig: Option<BoneRig>,
    /// Cars: the bone of each exhaust tag (`extras.mc3.exhaustBones`).
    pub exhaust_bones: std::collections::HashMap<String, usize>,
}

impl Scene {
    /// Multiplies the material colour of every primitive drawn by an instance in `pass` by `k` (meshes and
    /// materials shared with other passes are copied first, so only that pass changes).
    pub fn scale_pass_colors(&mut self, pass: Pass, k: [f32; 4]) {
        if k == [1.0; 4] {
            return;
        }
        let mut mesh_map = std::collections::HashMap::new();
        let mut material_map = std::collections::HashMap::new();
        for i in 0..self.instances.len() {
            if self.instances[i].pass != pass {
                continue;
            }
            let m = self.instances[i].mesh;
            let copy = *mesh_map.entry(m).or_insert_with(|| {
                let mut mesh = self.meshes[m].clone();
                for p in &mut mesh.primitives {
                    p.material = *material_map.entry(p.material).or_insert_with(|| {
                        let mut mat = self.materials[p.material].clone();
                        for (c, s) in mat.base_color.iter_mut().zip(k) {
                            *c *= s;
                        }
                        self.materials.push(mat);
                        self.materials.len() - 1
                    });
                }
                self.meshes.push(mesh);
                self.meshes.len() - 1
            });
            self.instances[i].mesh = copy;
        }
    }

    /// A scene holding only `instances` (indexing this scene's meshes) and the meshes, materials and textures they
    /// use, re-indexed.
    pub fn subset(&self, instances: Vec<Instance>) -> Scene {
        fn map(used: &mut Vec<usize>, i: usize) -> usize {
            used.iter().position(|&u| u == i).unwrap_or_else(|| {
                used.push(i);
                used.len() - 1
            })
        }
        let (mut meshes, mut materials, mut textures) = (Vec::new(), Vec::new(), Vec::new());
        let instances: Vec<Instance> = instances.into_iter().map(|i| Instance { mesh: map(&mut meshes, i.mesh), ..i }).collect();
        let meshes: Vec<Mesh> = meshes
            .iter()
            .map(|&m| {
                let mut mesh = self.meshes[m].clone();
                for p in &mut mesh.primitives {
                    p.material = map(&mut materials, p.material);
                }
                mesh
            })
            .collect();
        let materials: Vec<Material> = materials
            .iter()
            .map(|&m| {
                let mut mat = self.materials[m].clone();
                mat.base = mat.base.map(|t| map(&mut textures, t));
                mat.layer = match mat.layer {
                    Layer::Window { texture, tint } => Layer::Window { texture: map(&mut textures, texture), tint },
                    Layer::Detail { texture, scale } => Layer::Detail { texture: map(&mut textures, texture), scale },
                    Layer::GarageLightmap { texture, floor } => Layer::GarageLightmap { texture: map(&mut textures, texture), floor },
                    Layer::GarageCar { texture, mode, lit } => Layer::GarageCar { texture: map(&mut textures, texture), mode, lit },
                    Layer::Specular { texture, tint } => Layer::Specular { texture: map(&mut textures, texture), tint },
                    Layer::CarPaint { paint, vinyl, params } => Layer::CarPaint { paint: paint.map(|t| map(&mut textures, t)), vinyl: vinyl.map(|t| map(&mut textures, t)), params },
                    Layer::Rig { scale, morph, texgen, tinted, opaque, extra: RigPasses::Caliper { dot } } => Layer::Rig { scale, morph, texgen, tinted, opaque, extra: RigPasses::Caliper { dot: map(&mut textures, dot) } },
                    Layer::Rig { scale, morph, texgen, tinted, opaque, extra: RigPasses::Shiny { no_alpha, specular, texture: Some(st) } } => Layer::Rig { scale, morph, texgen, tinted, opaque, extra: RigPasses::Shiny { no_alpha, specular, texture: Some(map(&mut textures, st)) } },
                    other => other,
                };
                mat
            })
            .collect();
        Scene { meshes, materials, textures: textures.iter().map(|&t| self.textures[t].clone()).collect(), instances, ..Default::default() }
    }

    /// Adds `other`'s meshes, materials, textures and instances, re-indexed past this scene's.
    pub fn append(&mut self, other: Scene) {
        let (m, mt, t) = (self.meshes.len(), self.materials.len(), self.textures.len());
        self.textures.extend(other.textures);
        self.materials.extend(other.materials.into_iter().map(|mut mat| {
            mat.base = mat.base.map(|i| i + t);
            mat.layer = match mat.layer {
                Layer::Window { texture, tint } => Layer::Window { texture: texture + t, tint },
                Layer::Detail { texture, scale } => Layer::Detail { texture: texture + t, scale },
                Layer::GarageLightmap { texture, floor } => Layer::GarageLightmap { texture: texture + t, floor },
                Layer::GarageCar { texture, mode, lit } => Layer::GarageCar { texture: texture + t, mode, lit },
                Layer::Specular { texture, tint } => Layer::Specular { texture: texture + t, tint },
                Layer::CarPaint { paint, vinyl, params } => Layer::CarPaint { paint: paint.map(|i| i + t), vinyl: vinyl.map(|i| i + t), params },
                Layer::Rig { scale, morph, texgen, tinted, opaque, extra: RigPasses::Caliper { dot } } => Layer::Rig { scale, morph, texgen, tinted, opaque, extra: RigPasses::Caliper { dot: dot + t } },
                Layer::Rig { scale, morph, texgen, tinted, opaque, extra: RigPasses::Shiny { no_alpha, specular, texture: Some(st) } } => Layer::Rig { scale, morph, texgen, tinted, opaque, extra: RigPasses::Shiny { no_alpha, specular, texture: Some(st + t) } },
                other => other,
            };
            mat
        }));
        self.meshes.extend(other.meshes.into_iter().map(|mut mesh| {
            mesh.primitives.iter_mut().for_each(|p| p.material += mt);
            mesh
        }));
        self.instances.extend(other.instances.into_iter().map(|i| Instance { mesh: i.mesh + m, ..i }));
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Scene> {
        let path = path.as_ref();
        let (doc, buffers, images) =
            import_glb(path).with_context(|| format!("loading {}", path.display()))?;

        let textures = doc
            .textures()
            .map(|t| {
                let mut data = to_rgba(&images[t.source().index()])?;
                if let Some(extras) = t.extras() {
                    let v: serde_json::Value = serde_json::from_str(extras.get())?;
                    let (mut w, mut h) = (data.width, data.height);
                    for i in v["mc3"]["mips"].as_array().into_iter().flatten().filter_map(|i| i.as_u64()) {
                        let level = to_rgba(images.get(i as usize).context("mip image index")?)?;
                        (w, h) = ((w / 2).max(1), (h / 2).max(1));
                        if (level.width, level.height) != (w, h) {
                            break;
                        }
                        data.mips.push(level.rgba);
                    }
                    if let Some(i) = v["mc3"]["thumb"].as_u64() {
                        let thumb = to_rgba(images.get(i as usize).context("thumbnail image index")?)?;
                        if (thumb.width, thumb.height) == (16, 16) {
                            data.thumb = Some(thumb.rgba);
                            data.level_count = v["mc3"]["levelCount"].as_u64().unwrap_or(0).min(255) as u8;
                        }
                    }
                }
                Ok(data)
            })
            .collect::<Result<Vec<_>>>()?;

        let materials = doc.materials().map(material).collect::<Result<Vec<_>>>()?;

        let mut meshes = Vec::new();
        for mesh in doc.meshes() {
            let mut primitives = Vec::new();
            for prim in mesh.primitives() {
                let reader = prim.reader(|b| Some(&buffers[b.index()]));
                let positions: Vec<[f32; 3]> = reader.read_positions().context("POSITION")?.collect();
                let n = positions.len();
                let normals: Vec<[f32; 3]> = reader.read_normals().map(|r| r.collect()).unwrap_or(vec![[0.0, 1.0, 0.0]; n]);
                let colors: Vec<[f32; 4]> = reader.read_colors(0).map(|r| r.into_rgba_f32().collect()).unwrap_or(vec![[1.0; 4]; n]);
                let uv0: Vec<[f32; 2]> = reader.read_tex_coords(0).map(|r| r.into_f32().collect()).unwrap_or(vec![[0.0; 2]; n]);
                let uv1: Vec<[f32; 2]> = reader.read_tex_coords(1).map(|r| r.into_f32().collect()).unwrap_or_else(|| uv0.clone());
                // The custom `_DENT` attribute (the gltf crate drops the leading underscore).
                let dent: Option<Vec<[f32; 4]>> = prim
                    .attributes()
                    .find(|(s, _)| matches!(s, gltf::Semantic::Extras(name) if name.trim_start_matches('_') == "DENT"))
                    .and_then(|(_, a)| gltf::accessor::Iter::<[f32; 4]>::new(a, |b: gltf::Buffer| Some(&buffers[b.index()][..])))
                    .map(|it| it.map(|d| [d[0], d[1], d[2], d[3] + 1.0]).collect());
                let vertices = (0..n)
                    .map(|i| Vertex {
                        position: positions[i],
                        normal: normals[i],
                        color: colors[i],
                        uv0: uv0[i],
                        uv1: uv1[i],
                        dent: dent.as_ref().and_then(|d| d.get(i).copied()).unwrap_or_default(),
                    })
                    .collect();
                let indices = match reader.read_indices() {
                    Some(r) => r.into_u32().collect(),
                    None => (0..n as u32).collect(),
                };
                let material = prim.material().index().unwrap_or(usize::MAX);
                primitives.push(Primitive { vertices, indices, material });
            }
            meshes.push(Mesh { name: mesh.name().unwrap_or_default().to_owned(), primitives });
        }

        let mut instances = Vec::new();
        for scene in doc.scenes() {
            for node in scene.nodes() {
                collect_instances(&node, Mat4::IDENTITY, &mut instances);
            }
        }

        let spawn_shift = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|v| v["mc3"]["spawnShift"].as_f64())
            .map(|v| v as f32);
        let city_bounds = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|v| v["mc3"]["cityBounds"].as_array().cloned())
            .filter(|a| a.len() == 6)
            .map(|a| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32));
        let impact_shake = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|v| v["mc3"]["impactShake"].as_array().cloned())
            .filter(|a| a.len() == 4)
            .map(|a| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32));
        let driving_rumble = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|v| v["mc3"]["drivingRumble"].as_array().cloned())
            .filter(|a| a.len() == 3)
            .map(|a| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32));
        let empty_parts = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|mut v| serde_json::from_value(v["mc3"]["emptyParts"].take()).ok())
            .unwrap_or_default();
        let lod_rule = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|v| v["mc3"]["lodRule"].as_array().cloned())
            .filter(|a| a.len() == 8)
            .map(|a| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32));
        let exhaust = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|v| v["mc3"]["exhaust"].as_object().cloned())
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| {
                        let a = v.as_array()?;
                        (a.len() == 12).then(|| (k.clone(), std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let exhaust_rule = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|v| v["mc3"]["exhaustRule"].as_array().cloned())
            .map(|a| a.iter().map(|x| x.as_i64().unwrap_or(0) as i32).collect());
        let mc3 = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .map(|v| v["mc3"].clone())
            .unwrap_or_default();
        let drop_shadow = mc3["dropShadow"]
            .as_array()
            .map(|a| {
                let f: Vec<f32> = a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect();
                f.chunks_exact(15).map(|t| std::array::from_fn(|c| std::array::from_fn(|k| t[c * 5 + k]))).collect()
            })
            .unwrap_or_default();
        let camera_volumes = mc3["cameraVolumes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| {
                        let f: Vec<f32> = v.as_array()?.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect();
                        let (kind, planes) = f.split_first()?;
                        Some((*kind as u32, planes.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let popup_bound = mc3["popupBound"].as_u64().map(|v| v as u8);
        let volume_wheels = mc3["volumeWheels"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| {
                        let f = v.as_array().filter(|f| f.len() == 3)?;
                        Some(std::array::from_fn(|i| f[i].as_f64().unwrap_or(0.0) as f32))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let floats = |v: &serde_json::Value| -> Vec<f32> { v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_default() };
        let ints = |v: &serde_json::Value| -> Vec<i32> { v.as_array().map(|a| a.iter().map(|x| x.as_i64().unwrap_or(-1) as i32).collect()).unwrap_or_default() };
        fn arr<const N: usize>(f: Vec<f32>) -> Option<[f32; N]> {
            f.try_into().ok()
        }
        let skeleton = mc3["skeleton"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|b| {
                        let f = floats(b);
                        (f.len() == 13).then(|| (f[0] as i32, std::array::from_fn(|i| f[i + 1])))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let r = &mc3["boneRig"];
        let bone_rig = r.is_object().then(|| BoneRig {
            tips: r["tips"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|t| Some((t[0].as_u64()? as u8, t[1].as_u64()? as u8, t[2].as_i64()? as i32, arr(floats(&t[3]))?, arr(floats(&t[4]))?, arr(floats(&t[5]))?)))
                        .collect()
                })
                .unwrap_or_default(),
            blowers: ints(&r["blowers"]),
            valves: ints(&r["valves"]),
            valve_rest: r["valveRest"].as_array().map(|a| a.iter().filter_map(|m| arr(floats(m))).collect()).unwrap_or_default(),
            trunk: r["trunk"].as_i64().unwrap_or(-1) as i32,
            popups: ints(&r["popups"]),
            popup_angle: r["popupAngle"].as_f64().unwrap_or(0.0) as f32,
            aero: r["aero"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|t| Some((t[0].as_u64()? as u8, t[1].as_i64()? as i32, arr(floats(&t[2]))?, arr(floats(&t[3]))?, arr(floats(&t[4]))?)))
                        .collect()
                })
                .unwrap_or_default(),
            side_exhausts: ints(&r["sideExhausts"]),
            half_raise: r["halfRaise"].as_bool().unwrap_or(false),
            neon_shadow: r["neonShadow"].as_i64().unwrap_or(-1) as i32,
            handlebars: r["handlebars"].as_i64().unwrap_or(-1) as i32,
        });
        let exhaust_bones = mc3["exhaustBones"]
            .as_object()
            .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_u64()? as usize))).collect())
            .unwrap_or_default();
        let mut scene = Scene {
            meshes,
            materials,
            textures,
            instances,
            spawn_shift,
            drop_shadow,
            city_bounds,
            driving_rumble,
            impact_shake,
            empty_parts,
            lod_rule,
            exhaust,
            exhaust_rule,
            camera_volumes,
            popup_bound,
            volume_wheels,
            skeleton,
            bone_rig,
            exhaust_bones,
        };
        // Primitives without a material get a shared untextured one.
        if scene.meshes.iter().flat_map(|m| &m.primitives).any(|p| p.material == usize::MAX) {
            let fallback = scene.materials.len();
            scene.materials.push(Material { name: "fallback".into(), base: None, base_color: [0.63, 0.63, 0.67, 1.0], layer: Layer::None, uv_scroll: [0.0; 2], tex_matrix: None, slot: None, states: Vec::new(), pass: None, pass_after_carpaint: None, sweep: None, cull: false, rim: false, rim_insert: false, brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None });
            for p in scene.meshes.iter_mut().flat_map(|m| &mut m.primitives) {
                if p.material == usize::MAX {
                    p.material = fallback;
                }
            }
        }
        Ok(scene)
    }

    /// World-space bounds of all instances (min, max).
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for inst in &self.instances {
            for p in self.meshes[inst.mesh].primitives.iter().flat_map(|p| &p.vertices) {
                let w = inst.transform.transform_point3(Vec3::from(p.position));
                lo = lo.min(w);
                hi = hi.max(w);
            }
        }
        (lo, hi)
    }

    pub fn triangle_count(&self) -> usize {
        self.instances
            .iter()
            .map(|i| self.meshes[i.mesh].primitives.iter().map(|p| p.indices.len() / 3).sum::<usize>())
            .sum()
    }
}

impl Scene {
    /// Resolves every material's `states` over `base` (the drawing renderer's state, `gs::RenderState`) into its
    /// `pass` (R-08).
    pub fn resolve_material_states(&mut self, base: gs::RenderState) {
        self.wind_mirrored_brakes();
        // The wheel parts (tyre, rim, brake): the parts draw FUN_00304278 sets cull 2 before each, by its eleventh
        // argument, which its only caller FUN_002FD818 passes as 1 (0x2FE700); and the rear exhaust tips (cull 2, the
        // mirrored copy 1, which `exhaust_tips` draws reversed).
        let wheel: std::collections::HashSet<usize> = self
            .instances
            .iter()
            .filter(|i| is_culled_part(&i.name))
            .flat_map(|i| self.meshes[i.mesh].primitives.iter().map(|p| p.material))
            .collect();
        for (k, m) in self.materials.iter_mut().enumerate() {
            // GU-128: some interchangeable parts lack an instance list in the export.
            // Recover only known PS2 first-pass states (shaderlib + sibling .type records).
            // Explicit lists, including modded ones, always take precedence.
            if base == gs::RenderState::CARS && m.states.is_empty() {
                if let Layer::Rig { extra, opaque, .. } = &m.layer {
                    let fallback: &[(u8, u32)] = match (m.template(), extra) {
                        ("lit_textured", RigPasses::None) => &[(3, 0), (4, 5), (5, 32), (9, 7), (12, 1)],
                        ("chrome", RigPasses::None) if *opaque => &[(3, 0x1000A), (4, 1), (9, 15)],
                        ("emissive_headlight" | "emissive_brakelight", RigPasses::Emissive) => &[(3, 0), (4, 1)],
                        _ => &[],
                    };
                    m.states.extend_from_slice(fallback);
                }
            }
            let (pass, cull) = base.with(&m.states).pass_and_cull();
            m.pass = pass.filter(|_| !m.states.is_empty());
            // Carpaint's draw FUN_003B6DC8 restores none of its list (`gs::CARPAINT_STATES`), so a material drawn after
            // one in the same pass starts from the base with that list applied (GU-126).
            m.pass_after_carpaint = base.with(&gs::CARPAINT_STATES).with(&m.states).pass_and_cull().0.filter(|_| !m.states.is_empty());
            // The cull of a material drawn by a sweep (the car's own materials) or by the wheel parts draw.
            m.cull = cull && (m.sweep.is_some() || wheel.contains(&k));
        }
    }
}

impl Scene {
    /// The right wheels' brakes are the left model mirrored (rim matrix × diag(1, 1, −1)), and the PS2 shows their
    /// outer faces under the same cull 2 as the left ones: live on PCSX2 the disc draws on both sides with
    /// `brake_rotor`'s cull 2 or 0 and on neither with 1, one state word (0xCA) for both. What compensates the
    /// mirroring there is not traced. Here the mirrored instances draw a copy wound the other way.
    fn wind_mirrored_brakes(&mut self) {
        let mut copies = std::collections::HashMap::new();
        for k in 0..self.instances.len() {
            let i = &self.instances[k];
            if !i.name.contains("brake.ppf#") || i.transform.determinant() >= 0.0 {
                continue;
            }
            let source = i.mesh;
            let copy = *copies.entry(source).or_insert_with(|| {
                let mut mesh = self.meshes[source].clone();
                for t in mesh.primitives.iter_mut().flat_map(|p| p.indices.chunks_exact_mut(3)) {
                    t.swap(1, 2);
                }
                self.meshes.push(mesh);
                self.meshes.len() - 1
            });
            self.instances[k].mesh = copy;
        }
    }
}

/// An instance FUN_00304278 draws culled: a tyre, rim, brake or rear exhaust tip library model.
pub fn is_culled_part(name: &str) -> bool {
    ["tire.ppf#", "rim.ppf#", "brake.ppf#", "exhaust.ppf#"].iter().any(|k| name.contains(k))
}

fn collect_instances(node: &gltf::Node, parent: Mat4, out: &mut Vec<Instance>) {
    let transform = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if let Some(mesh) = node.mesh() {
        let pass = node
            .extras()
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|v| v["mc3"]["pass"].as_str().map(str::to_owned))
            .map(|p| match p.as_str() {
                "opaque" => Pass::Opaque,
                "additive" => Pass::Additive,
                "decal" => Pass::Decal,
                "blend" => Pass::Blend,
                "sky" => Pass::Sky,
                "skyreflect" => Pass::SkyReflect,
                "prop" => Pass::Prop,
                "propreflect" => Pass::PropReflect,
                "propground" => Pass::PropGround,
                "propdefault" => Pass::PropDefault,
                "card" => Pass::Card,
                "cardalpha" => Pass::CardAlpha,
                "cardreflect" => Pass::CardReflect,
                "water" => Pass::Water,
                "overwrite" => Pass::Overwrite,
                "templateopaque" => Pass::TemplateOpaque,
                "templateadditive" => Pass::TemplateAdditive,
                "templatedecal" => Pass::TemplateDecal,
                "templatedecalblend" => Pass::TemplateDecalBlend,
                "templateblend" => Pass::TemplateBlend,
                "templatecutout" => Pass::TemplateCutout,
                "templatecutoutblend" => Pass::TemplateCutoutBlend,
                "templatecutoutdecal" => Pass::TemplateCutoutDecal,
                _ => Pass::Default,
            })
            .unwrap_or_else(|| {
                // Legacy ModelLoader.LoadSlot exports tyre rubber without render states.
                // The low texture alpha is not coverage. Use the opaque model pass.
                if node.name().is_some_and(|name| name.starts_with("resources/vehicle/tire.ppf#")) {
                    Pass::TypeOpaque
                } else {
                    Pass::Default
                }
            });
        let extras = node.extras().as_ref().and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok());
        let lod = extras.as_ref().and_then(|v| v["mc3"]["lod"].as_u64()).map(|l| l as u8);
        let parts = extras
            .as_ref()
            .and_then(|v| v["mc3"]["parts"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|p| Some((p[0].as_str()?.to_owned(), p[1].as_u64()? as u8)))
            .collect();
        let sphere = extras.as_ref().and_then(|v| v["mc3"]["sphere"].as_array().cloned()).and_then(|a| {
            let f: Vec<f32> = a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect();
            (f.len() == 4).then(|| [f[0], f[1], f[2], f[3]])
        });
        let pvs = extras.as_ref().and_then(|v| Some((v["mc3"]["pvs"][0].as_u64()? as u8, v["mc3"]["pvs"][1].as_u64()? as u32)));
        let reflected = extras.as_ref().and_then(|v| v["mc3"]["reflected"].as_bool()).unwrap_or(false);
        let states = extras
            .as_ref()
            .and_then(|v| v["mc3"]["states"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|p| Some((p[0].as_u64()? as u8, p[1].as_u64()? as u32)))
            .collect();
        let bone = extras.as_ref().and_then(|v| v["mc3"]["bone"].as_u64()).map(|b| b as u16);
        let rim_look = extras.as_ref().and_then(|v| v["mc3"]["rimLook"].as_u64()).unwrap_or(0) as u8;
        out.push(Instance { mesh: mesh.index(), transform, name: node.name().unwrap_or_default().to_owned(), pass, lod, rim_look, parts, sphere, pvs, reflected, states, bone });
    }
    for child in node.children() {
        collect_instances(&child, transform, out);
    }
}

impl Material {
    pub fn is_decal(&self) -> bool {
        self.slot.as_deref() == Some("__logo__") && self.name.contains("car_decal#")
    }

    /// Keep the separate masked chrome badge material intact.
    pub fn set_decal_color(&mut self, color: vinyl::DecalColor) {
        if !self.is_decal() { return; }
        if let Layer::Rig { scale, extra, .. } = &mut self.layer {
            *scale = color.scale();
            *extra = if color.chrome {
                RigPasses::Masked { texgen: [0.8, 0.5, 0.5, color.rgba[3]], specular: false, lit: true, overlay: false }
            } else { RigPasses::None };
        }
    }

    /// A rim chrome material (`rim`) with the car's `rim_chrome_color` (r, g, b, lift): the class draw FUN_003BDC50 /
    /// FUN_003BE4D0 re-uploads the rig ambient as amb + (1 − amb) · lift (FUN_002AE1D0) and writes `basecolor` =
    /// (int)(c · 255) & 0xFF per channel with alpha 0x80, which `texcombine modulate2x` makes mem 42 = basecolor / 128.
    pub fn set_rim_chrome(&mut self, c: [f32; 4]) {
        if !self.rim {
            return;
        }
        if let Layer::Rig { scale, texgen, extra, .. } = &mut self.layer {
            *scale = wheel_scale(c, scale[3]);
            if let Some(t) = texgen {
                t[3] = c[3];
            }
            if let RigPasses::Masked { texgen, .. } = extra {
                texgen[3] = c[3];
            }
        }
    }

    /// GU-173: the lod a car class draw passes to FUN_003B5F50 for the reflection layer the engine draws with the
    /// texgen scale, which the draw sets to lod · (0.35 + 0.65 · (fov − 25) / 40) each frame: 1 (DAT_00618988) for the
    /// classes below, 0.5 for `tire`. None for the templates whose class makes no call (`carpaint_novinyl`,
    /// `brake_caliper`, the base renderer's, ...), which keep the compiled scale.
    pub fn fov_lod(&self) -> Option<f32> {
        const LOD1: &[&str] = &[
            "chrome", "aa_chrome", "exhaust_chrome", "masked_chrome", "aa_trim", "default_shiny", "default_shiny_rim",
            "default_shiny_rim_no_alpha", "more_chrome_wheel", "more_chrome_wheel_hi_lod", "more_chrome_wheel_hi_lod_aa",
            "tex_overlay_chrome_wheel_hi_lod", "tex_overlay", "subtract_chrome_wheel_hi_lod", "brake_rotor", "bike_brake_rotor",
            "bike_brake_rotor_no_glow", "sprocket", "rubber", "colored_glass", "emissive_taillight", "emissive_brakelight",
            "emissive_thirdbrakelight", "emissive_reverselight", "emissive_headlight", "player_taillight", "player_brakelight",
            "player_third_brakelight", "player_reverselight", "emissive_coplight_pass1", "emissive_coplightbar",
        ];
        let segments = self.name.split(['#', '@', ':', '~', '+']);
        let mut lod = None;
        for seg in segments {
            if LOD1.contains(&seg) {
                lod = Some(1.0);
            } else if seg == "tire" {
                lod = Some(0.5);
            }
        }
        lod
    }

    /// The car classes drawn with the GS's AA1 edge anti-aliasing (GU-126 / GU-127): `aa_trim` (class 0x28, draw
    /// setup FUN_003BB620) and `aa_chrome` (0x29, FUN_003BBB88), both behind DAT_00618980 (1 in the executable's data,
    /// no writer), and `more_chrome_wheel_hi_lod_aa` (FUN_003BDFF0, always). Each calls FUN_002AD160(1, 1, 0, 0)
    /// before its draw (PRMODE TME | AA1, sent by the state flush FUN_002AD1D8) and FUN_002AD160(1, 0, 0, 0) after.
    pub fn aa1(&self) -> bool {
        matches!(self.template(), "aa_trim" | "aa_chrome" | "more_chrome_wheel_hi_lod_aa")
    }

    pub fn template(&self) -> &str {
        let key = self.name.split('#').next().unwrap_or_default();
        key.rsplit(['@', ':']).next().unwrap_or_default()
    }

    /// Whether [`Self::set_body_chrome`] gives this material the body's colour (false) or the exhaust's (true).
    pub fn body_chrome(&self) -> Option<bool> {
        match self.template() {
            _ if self.name.contains('~') => None,
            "chrome" | "aa_chrome" | "masked_chrome" => Some(false),
            // The rear tips' chrome is their own model's `chrome_color_r..a`, which FUN_002F7E10 gives the same colour.
            "exhaust_chrome" | "exhaust_tip_chrome" | "exhaust_tip_aa_chrome" => Some(true),
            _ => None,
        }
    }

    /// The body's chrome classes with the car's colours (r, g, b, lift). The car pack's model object names the registry
    /// slots the car update FUN_002FC880 writes every frame: +0x84..+0x8A `chrome_color_r..a` (`chrome`, `aa_chrome`,
    /// `masked_chrome`; FUN_002F7F00), +0x8C..+0x92 `side_exhaust_chrome_color_r..a` (`exhaust_chrome`; FUN_002F7E10)
    /// and +0x7C..+0x82 `trim_color_r..a` (`aa_trim`; FUN_002F7C98 copies 0.9 for r, g and b and
    /// stores a constant 0 as the lift, 0x2F7D04). An instance with its own
    /// arguments keeps them: the exporter ends its key with `~r,g,b,lift`.
    pub fn set_body_chrome(&mut self, chrome: [f32; 4], exhaust: [f32; 4]) {
        let template = self.template();
        let c = match self.body_chrome() {
            Some(false) => chrome,
            Some(true) => exhaust,
            None if template == "aa_trim" && !self.name.contains('~') => [0.9, 0.9, 0.9, 0.0],
            None => return,
        };
        let Layer::Rig { scale, texgen, extra, .. } = &mut self.layer else { return };
        if let RigPasses::Masked { texgen, .. } = extra {
            // `texcombine modulate`: basecolor / 255.
            let alpha = scale[3];
            *scale = wheel_scale(c, 0.0).map(|x| x * 128.0 / 255.0);
            scale[3] = alpha;
            texgen[3] = c[3];
            return;
        }
        *scale = wheel_scale(c, scale[3]);
        if let Some(t) = texgen.as_mut() {
            t[3] = c[3];
        }
    }

    /// A brake caliper with the car's caliper colour (`caliperR..A`, FUN_002F7A98): FUN_003B94E8 writes `basecolor` as
    /// the rim insert's draw does.
    pub fn set_caliper(&mut self, c: [f32; 4]) {
        if self.brake != Some(BrakeShader::Caliper) {
            return;
        }
        if let Layer::Rig { scale, .. } = &mut self.layer {
            *scale = insert_scale(c);
        }
    }

    /// A rim insert (`rim_insert`) with the car's `rim_insert_color` (r, g, b, a): the class draw FUN_003BD7E0 writes
    /// `basecolor` = (int)(c · 255) & 0xFF per channel, alpha ((int)(a · 255) + 1) >> 1 (state 8, restored to
    /// 0x80FFFFFF after), which under `texcombine modulate2x` and the neutral instance colour 0x80FFFFFF is mem 42 as
    /// stored (FUN_002AD1D8 0x2AD974 skips the product); the scale is mem 42 / 128.
    pub fn set_rim_insert(&mut self, c: [f32; 4]) {
        if !self.rim_insert {
            return;
        }
        if let Layer::Rig { scale, .. } = &mut self.layer {
            *scale = insert_scale(c);
        }
    }
}

pub fn wheel_scale(c: [f32; 4], alpha: f32) -> [f32; 4] {
    let byte = |x: f32| ((x * 255.0) as i32 & 0xFF) as f32 / 128.0;
    [byte(c[0]), byte(c[1]), byte(c[2]), alpha]
}

pub fn insert_scale(c: [f32; 4]) -> [f32; 4] {
    wheel_scale(c, (((c[3] * 255.0) as i32 + 1) >> 1) as f32 / 128.0)
}

fn material(m: gltf::Material) -> Result<Material> {
    let pbr = m.pbr_metallic_roughness();
    let base = pbr.base_color_texture().map(|t| t.texture().index());
    let mut layer = Layer::None;
    let mut uv_scroll = [0.0; 2];
    let mut city = None;
    let mut slot = None;
    let mut states = Vec::new();
    let mut sweep = None;
    let mut light = None;
    let mut rim = false;
    let mut rim_insert = false;
    let mut rim_own: Option<[f32; 4]> = None;
    let mut brake = None;
    let mut rider = None;
    let mut vu15 = None;
    let mut pre_body = false;
    if let Some(extras) = m.extras() {
        let v: serde_json::Value = serde_json::from_str(extras.get())?;
        if let Some(class) = v["mc3"]["riderClass"].as_u64() {
            let mc3 = &v["mc3"];
            let bytes = |key: &str| -> Option<[u8; 4]> {
                let a = mc3[key].as_array()?;
                (a.len() == 4).then(|| std::array::from_fn(|k| a[k].as_u64().unwrap_or(0) as u8))
            };
            rider = Some(RiderPasses {
                class: class as u8,
                prev_class: mc3["prevClass"].as_u64().unwrap_or(0) as u8,
                base1: bytes("base1"),
                base2: bytes("base2"),
                blend1: mc3["blend1"].as_u64().unwrap_or(0x0A) as u32,
                blend2: mc3["blend2"].as_u64().map(|b| b as u32),
                second: mc3["second"].as_u64().map(|t| t as usize),
                second_slot: mc3["secondSlot"].as_str().map(str::to_owned),
                record: None,
                chrome: None,
                modulate2x: [false; 2],
            });

        }
        slot = v["mc3"]["slot"].as_str().map(str::to_owned);
        // A rider's first texture's runtime slot (`rider_chrome`, `visor_astronaut`: `__envmap__`).
        if rider.is_some() && slot.is_none() {
            slot = v["mc3"]["texture"].as_str().filter(|t| t.starts_with("__")).map(str::to_owned);
        }
        sweep = v["mc3"]["sweep"].as_u64().map(|s| s as u8);
        rim = v["mc3"]["rim"].as_bool().unwrap_or(false);
        rim_insert = v["mc3"]["rimInsert"].as_bool().unwrap_or(false);
        // GU-125: a `.type` pass of VU program 15 (no vertex colour), its mem 42 before the instance colour.
        vu15 = v["mc3"]["vu15"].as_array().and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32, a.get(3)?.as_f64()? as f32]));
        light = match v["mc3"]["light"].as_str() {
            Some("headlight") => Some(LightLens::Headlight),
            Some("taillight") => Some(LightLens::Taillight),
            Some("brakelight") => Some(LightLens::Brakelight),
            Some("reverselight") => Some(LightLens::Reverselight),
            Some("thirdbrake") => Some(LightLens::ThirdBrake),
            Some("glassHeadlight") => Some(LightLens::GlassHeadlight),
            Some("glassBrakelight") => Some(LightLens::GlassBrakelight),
            Some("chromeHeadlight") => Some(LightLens::ChromeHeadlight),
            Some("coplight") => Some(LightLens::Coplight),
            Some("coplightLeft") => Some(LightLens::CoplightLeft),
            Some("coplightRight") => Some(LightLens::CoplightRight),
            _ => None,
        };
        pre_body = vu15.is_some() && v["mc3"]["preBody"].as_bool().unwrap_or(false);
        // GU-127: a rim instance with its own colour, which its class draw uses in place of the car's.
        rim_own = v["mc3"]["rimColour"].as_array().and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32, a.get(3)?.as_f64()? as f32]));
        brake = match v["mc3"]["brake"].as_str() {
            Some("caliper") => Some(BrakeShader::Caliper),
            Some("rotor") => Some(BrakeShader::Rotor),
            Some("bikeRotor") => Some(BrakeShader::BikeRotor),
            _ => None,
        };
        states = v["mc3"]["states"].as_array().map(|a| a.iter().filter_map(|p| Some((p[0].as_u64()? as u8, p[1].as_u64()? as u32))).collect()).unwrap_or_default();
        if v.get("mc3").is_some_and(|mc3| mc3["kind"] == "water") {
            layer = Layer::Water;
        } else if let Some(mc3) = v.get("mc3").filter(|mc3| mc3["kind"] == "rig") {
            let s: Vec<f32> = mc3["litScale"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
            // Older exports without litScale: modulate2x with a neutral basecolor (255 / 128, alpha 1).
            let scale = if s.len() == 4 { [s[0], s[1], s[2], s[3]] } else { [255.0 / 128.0, 255.0 / 128.0, 255.0 / 128.0, 1.0] };
            // `morph`: program 10 (`specular2_dc`) runs the carpaint morph stage (vu1.md).
            let t: Vec<f32> = mc3["texgen"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
            let texgen = (t.len() == 4).then(|| [t[0], t[1], t[2], t[3]]);
            let f: Vec<f32> = mc3["fresnel"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
            let m: Vec<f32> = mc3["masked"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
            let c: Vec<f32> = mc3["carbon"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
            let extra = if f.len() == 4 {
                RigPasses::Window { params: [f[0], f[1], f[2], f[3]] }
            } else if c.len() == 2 {
                RigPasses::Carbon { uv: [c[0], c[1]] }
            } else if m.len() == 4 {
                RigPasses::Masked {
                    texgen: [m[0], m[1], m[2], m[3]],
                    specular: mc3["maskedMap"] == "__specular__",
                    // A rim keeping its own colour (`rimColour`) runs program 17's lit pass like the others.
                    lit: mc3["maskedLit"].as_bool().unwrap_or(false) || mc3["rimColour"].is_array(),
                    overlay: mc3["rimOverlay"].as_bool().unwrap_or(false),
                }
            } else if let Some(shiny) = mc3["shiny"].as_str() {
                RigPasses::Shiny { no_alpha: shiny == "blend", specular: mc3["shinyMap"] == "__specular__", texture: mc3["shinyTexture"].as_u64().map(|t| t as usize) }
            } else if let Some(dot) = mc3["dot"].as_u64() {
                RigPasses::Caliper { dot: dot as usize }
            } else if mc3["glassMap"].as_bool().unwrap_or(false) {
                RigPasses::GlassMap
            } else if mc3["emissive"].as_bool().unwrap_or(false) {
                RigPasses::Emissive
            } else if let Some(map) = mc3["rubber"].as_str() {
                RigPasses::Rubber { specular: map == "__specular__" }
            } else if mc3["tyre"].as_bool().unwrap_or(false) {
                RigPasses::Tyre
            } else if mc3["paintFresnel"].as_bool().unwrap_or(false) {
                RigPasses::PaintFresnel
            } else if mc3["cpv"].as_bool().unwrap_or(false) {
                RigPasses::VertexColour
            } else {
                RigPasses::None
            };
            layer = Layer::Rig { scale, morph: mc3["morph"].as_bool().unwrap_or(false), texgen, tinted: false, opaque: mc3["opaque"].as_bool().unwrap_or(false), extra };
        } else if v.get("mc3").is_some_and(|mc3| mc3["kind"] == "basecolor") {
            layer = Layer::BaseColor;
        } else if v.get("mc3").is_some_and(|mc3| mc3["kind"] == "slot") {
            // Only a runtime slot (`slot`), drawn with its preview colour unless the engine binds the car's image.
        } else if v.get("mc3").is_some_and(|mc3| mc3["kind"] == "carpaint") {
            // The carpaint shader class defaults (FUN_003B6790); the car's own values replace them. Its draw replays the
            // class's state list, not a template stream (`gs::CARPAINT_STATES`).
            layer = Layer::CarPaint { paint: None, vinyl: None, params: [0.0, 0.2, 0.9, 0.99] };
            if states.is_empty() {
                states = gs::CARPAINT_STATES.to_vec();
            }
        } else if let Some(mc3) = v.get("mc3").filter(|mc3| mc3["kind"] == "card") {
            let s: Vec<f32> = mc3["uvScroll"].as_array().context("uvScroll")?.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect();
            uv_scroll = [*s.first().context("uvScroll")?, *s.get(1).context("uvScroll")?];
            city = (mc3["billboard"] == true).then_some(CityMotion::Card);
        } else if let Some(frames) = v.get("mc3").and_then(|mc3| mc3["frames"].as_array()) {
            let textures: Vec<usize> = frames.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect();
            city = (1 < textures.len()).then(|| CityMotion::Frames { rate: v["mc3"]["frameRate"].as_f64().unwrap_or(0.0) as f32, textures });
        } else if let Some(mc3) = v.get("mc3").filter(|mc3| mc3.get("layerTexture").is_some()) {
            // (Other `mc3` extras, e.g. the skinned characters' `shader` / `texture` names, add no layer.)
            let texture = mc3["layerTexture"].as_u64().context("layerTexture")? as usize;
            let floats = |key: &str| -> Vec<f32> {
                mc3[key].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default()
            };
            layer = match mc3["kind"].as_str() {
                Some("window") => {
                    let t = floats("tint");
                    Layer::Window { texture, tint: [t[0], t[1], t[2], t.get(3).copied().unwrap_or(1.0)] }
                }
                Some("specular") => {
                    let t = floats("tint");
                    Layer::Specular { texture, tint: [t[0], t[1], t[2], t.get(3).copied().unwrap_or(1.0)] }
                }
                Some("garageLightmap") => Layer::GarageLightmap {
                    texture, floor: floats("tint").get(3).copied().context("garage lightmap alpha")? != 0.0,
                },
                Some("garageCar") => {
                    let t = floats("tint");
                    Layer::GarageCar { texture, mode: *t.first().context("garage car mode")? as u8, lit: t.get(1).is_some_and(|l| *l != 0.0) }
                }
                Some("detail") => {
                    let s = floats("layerScale");
                    Layer::Detail { texture, scale: [s[0], s[1]] }
                }
                other => bail!("unknown mc3 layer kind {other:?}"),
            };
        }
    }
    // A rider's first pass overwrites the frame (`ps2blend 0 0 As Cs`, 0x0A) or blends (`visor_normal`, 0x44, alpha
    // test always).
    let pass = rider.as_ref().map(|r| if r.blend1 & 0xFF == 0x0A { Pass::Opaque } else { Pass::Translucent });
    let mut material = Material { name: m.name().unwrap_or_default().to_owned(), base, base_color: pbr.base_color_factor(), layer, uv_scroll, tex_matrix: None, slot, states, pass, pass_after_carpaint: None, sweep, cull: false, rim, rim_insert, brake, rider, vu15, pre_body, light, city };
    if let Some(c) = rim_own {
        // Set once with the instance's colour; `rim` stays false so the car's `RimChromecolor` does not replace it.
        material.rim = true;
        material.set_rim_chrome(c);
        material.rim = false;
    }
    Ok(material)
}

fn to_rgba(img: &gltf::image::Data) -> Result<TextureData> {
    use gltf::image::Format;
    let px = (img.width * img.height) as usize;
    let rgba = match img.format {
        Format::R8G8B8A8 => img.pixels.clone(),
        Format::R8G8B8 => img.pixels.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        Format::R8 => img.pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        Format::R8G8 => img.pixels.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        other => bail!("unsupported image format {other:?}"),
    };
    debug_assert_eq!(rgba.len(), px * 4);
    Ok(TextureData { width: img.width, height: img.height, rgba, ..Default::default() })
}

/// What a city shader class changes with the clock or the camera.
#[derive(Clone, Debug, PartialEq)]
pub enum CityMotion {
    /// Class 0x13 (`city_flarebg` / `city_flarelightmap`, FUN_005971C0): the instance turns about its y axis to the
    /// camera, with its place in the scroll clock and the mirroring.
    Card,
    /// Class 0x14 (`city_texanimation`, FUN_00597958): texture (int)(rate · clock) % count.
    Frames { rate: f32, textures: Vec<usize> },
}

#[cfg(test)]
mod data_tests {
    use super::*;

    #[test]
    fn only_untagged_tyre_slots_get_the_opaque_model_fallback() {
        let scene = gltf::Gltf::from_slice(br#"{
            "asset":{"version":"2.0"},
            "meshes":[{"primitives":[]}],
            "nodes":[
                {"mesh":0,"name":"resources/vehicle/tire.ppf#6"},
                {"mesh":0,"name":"resources/vehicle/rim.ppf#6"},
                {"mesh":0,"name":"resources/vehicle/tire.ppf#34","extras":{"mc3":{"pass":"blend"}}}
            ]
        }"#).unwrap();
        let mut instances = Vec::new();
        for node in scene.nodes() {
            collect_instances(&node, Mat4::IDENTITY, &mut instances);
        }
        let passes: Vec<_> = instances.iter().map(|i| i.pass).collect();
        assert_eq!(passes, [Pass::TypeOpaque, Pass::Default, Pass::Blend]);
    }

    #[test]
    fn body_chrome_takes_the_car_colours() {
        let make = |name: &str, extra: RigPasses| {
            let masked = matches!(extra, RigPasses::Masked { .. });
            Material { name: name.into(), base: None, base_color: [1.0; 4], layer: Layer::Rig { scale: if masked { [1.0; 4] } else { [0.0, 255.0 / 128.0, 0.0, 1.0] }, morph: false, texgen: (!masked).then_some([0.8, 0.5, 0.5, 1.0]), tinted: false, opaque: true, extra }, uv_scroll: [0.0; 2], tex_matrix: None, slot: Some("__envmap__".into()), states: Vec::new(), pass: None, pass_after_carpaint: None, sweep: None, cull: false, rim: false, rim_insert: false, brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None }
        };
        let set = |name: &str| {
            let mut m = make(name, RigPasses::None);
            m.set_body_chrome([1.0, 1.0, 1.0, 0.2], [1.0, 0.0, 0.0, 0.5]);
            let Layer::Rig { scale, texgen: Some(t), .. } = m.layer else { panic!() };
            (scale, t[3])
        };
        let full = 255.0 / 128.0;
        assert_eq!(set("colour:chrome#__envmap__"), ([full, full, full, 1.0], 0.2));
        assert_eq!(set("colour:exhaust_chrome#__envmap__"), ([full, 0.0, 0.0, 1.0], 0.5));
        assert_eq!(set("colour:aa_trim#__metalflake__"), ([229.0 / 128.0, 229.0 / 128.0, 229.0 / 128.0, 1.0], 0.0));
        // Its own arguments, and another class.
        assert_eq!(set("colour:chrome#__envmap__~0,255,0,1"), ([0.0, full, 0.0, 1.0], 1.0));
        assert_eq!(set("colour:car_decal#__logo__"), ([0.0, full, 0.0, 1.0], 1.0));
        let mut m = make("logo@masked_chrome", RigPasses::Masked { texgen: [0.8, 0.5, 0.5, 1.0], specular: false, lit: false, overlay: false });
        m.set_body_chrome([1.0, 0.0, 1.0, 0.2], [0.0; 4]);
        assert!(matches!(m.layer, Layer::Rig { scale: [1.0, 0.0, 1.0, 1.0], extra: RigPasses::Masked { texgen: [0.8, 0.5, 0.5, 0.2], .. }, .. }), "{:?}", m.layer);
    }

    #[test]
    fn aa1_classes_are_the_three_anti_aliased_templates() {
        let m = |name: &str| Material { name: name.into(), base: None, base_color: [1.0; 4], layer: Layer::None, uv_scroll: [0.0; 2], tex_matrix: None, slot: None, states: Vec::new(), pass: None, pass_after_carpaint: None, sweep: None, cull: false, rim: false, rim_insert: false, brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None };
        for name in [
            "colour:aa_trim#__metalflake__",
            "colour:aa_chrome#__envmap__",
            "colour:aa_chrome#__specular__",
            "colour:more_chrome_wheel_hi_lod_aa#__envmap__",
            "colour:more_chrome_wheel_hi_lod_aa#__envmap__~own(1,1,1,0.2)",
        ] {
            assert!(m(name).aa1(), "{name}");
        }
        for name in ["colour:chrome#__envmap__", "colour:more_chrome_wheel_hi_lod#__envmap__", "colour:carpaint#__vinyl__", "aa_trim_like", ""] {
            assert!(!m(name).aa1(), "{name}");
        }
    }

    #[test]
    fn fov_scaled_classes_are_named_by_their_template() {
        let m = |name: &str| Material { name: name.into(), base: None, base_color: [1.0; 4], layer: Layer::None, uv_scroll: [0.0; 2], tex_matrix: None, slot: None, states: Vec::new(), pass: None, pass_after_carpaint: None, sweep: None, cull: false, rim: false, rim_insert: false, brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None };
        assert_eq!(m("colour:chrome#__envmap__").fov_lod(), Some(1.0));
        assert_eq!(m("colour:more_chrome_wheel_hi_lod#__specular__~own(1,1,1,0.2)").fov_lod(), Some(1.0));
        assert_eq!(m("resources/vehicle/rim.ppf#143@6040@more_chrome_wheel#__specular__").fov_lod(), Some(1.0));
        assert_eq!(m("resources/vehicle/rim.ppf#2@58c0@default_shiny_rim#__envmap__").fov_lod(), Some(1.0));
        assert_eq!(m("colour:carpaint_novinyl#__metalflake__").fov_lod(), None);
        assert_eq!(m("resources/vehicle/brake.ppf#3@40@brake_caliper").fov_lod(), None);
    }

    #[test]
    fn rim_chrome_takes_the_car_colour() {
        let mut m = Material { name: "m".into(), base: None, base_color: [1.0; 4], layer: Layer::Rig { scale: [255.0 / 128.0, 255.0 / 128.0, 255.0 / 128.0, 1.0], morph: false, texgen: Some([0.8, 0.5, 0.5, 0.2]), tinted: false, opaque: true, extra: RigPasses::None }, uv_scroll: [0.0; 2], tex_matrix: None, slot: Some("__envmap__".into()), states: Vec::new(), pass: None, pass_after_carpaint: None, sweep: None, cull: false, rim: true, rim_insert: false, brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None };
        // `gold` (1, 0.85, 0.55, 0.5): basecolor bytes (255, 216, 140) / 128, lift 0.5.
        m.set_rim_chrome([1.0, 0.849999, 0.549999, 0.5]);
        assert_eq!(m.layer, Layer::Rig { scale: [255.0 / 128.0, 216.0 / 128.0, 140.0 / 128.0, 1.0], morph: false, texgen: Some([0.8, 0.5, 0.5, 0.5]), tinted: false, opaque: true, extra: RigPasses::None });
        // Not a rim: unchanged.
        let mut n = Material { rim: false, ..m.clone() };
        n.set_rim_chrome([0.0; 4]);
        assert_eq!(n.layer, m.layer);
    }

    #[test]
    fn brake_glow_follows_the_temperature() {
        let near = |a: ([f32; 3], f32), b: ([f32; 3], f32)| a.0.iter().zip(b.0).all(|(x, y)| (x - y).abs() < 1e-6) && (a.1 - b.1).abs() < 1e-6;
        assert!(near(BrakeShader::Rotor.glow(0.0), ([1.0; 3], 0.0)));
        assert!(near(BrakeShader::Rotor.glow(0.5), ([1.0, 0.6, 0.5], 0.25)));
        assert!(near(BrakeShader::Rotor.glow(1.0), ([1.0, 0.8, 0.6], 1.0)));
        assert!(near(BrakeShader::BikeRotor.glow(1.0), ([1.0, 1.0, 0.4], 1.0)));
    }

    #[test]
    fn rim_insert_takes_the_car_colour() {
        // The export's class defaults (1, 0.1, 0.1, 1): basecolor (255, 25, 25, 128) = mem 42 (neutral instance colour).
        let mut m = Material { name: "m".into(), base: None, base_color: [1.0; 4], layer: Layer::Rig { scale: [0.0; 4], morph: false, texgen: None, tinted: false, opaque: false, extra: RigPasses::VertexColour }, uv_scroll: [0.0; 2], tex_matrix: None, slot: None, states: Vec::new(), pass: None, pass_after_carpaint: None, sweep: None, cull: false, rim: false, rim_insert: true, brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None };
        m.set_rim_insert([1.0, 0.1, 0.1, 1.0]);
        assert!(matches!(m.layer, Layer::Rig { scale: [s0, s1, s2, s3], .. } if s0 == 255.0 / 128.0 && s1 == 25.0 / 128.0 && s2 == 25.0 / 128.0 && s3 == 1.0), "{:?}", m.layer);
        // Alpha 0.5: (127 + 1) >> 1 = 64.
        m.set_rim_insert([0.0, 0.5, 1.0, 0.5]);
        assert!(matches!(m.layer, Layer::Rig { scale: [s0, s1, _, s3], .. } if s0 == 0.0 && s1 == 127.0 / 128.0 && s3 == 0.5), "{:?}", m.layer);
        let mut n = Material { rim_insert: false, ..m.clone() };
        n.set_rim_insert([1.0; 4]);
        assert_eq!(n.layer, m.layer);
    }

    #[test]
    fn cpv_rig_materials_take_the_vertex_colour() {
        // VU program 1's lit branch (`extras.mc3.cpv`, the exporter's Model.VertexColour).
        let gltf = r#"{"asset":{"version":"2.0"},"materials":[{"name":"w","extras":{"mc3":{"kind":"rig","litScale":[1.9921875,1.9921875,1.9921875,0.5],"cpv":true}}}]}"#;
        let doc = gltf::Gltf::from_slice(gltf.as_bytes()).unwrap();
        let m = material(doc.materials().next().unwrap()).unwrap();
        assert!(matches!(m.layer, Layer::Rig { extra: RigPasses::VertexColour, scale: [_, _, _, 0.5], .. }));
    }

    #[test]
    fn program_15_type_materials_carry_their_mem_42() {
        // GU-125: `extras.mc3.vu15` (the exporter's Model.Program15), with or without `ambient_body`'s kind.
        let gltf = r#"{"asset":{"version":"2.0"},"materials":[{"name":"b","extras":{"mc3":{"kind":"basecolor","vu15":[0.5019608,0.5019608,0.5019608,1]}}},{"name":"l","extras":{"mc3":{"vu15":[1,1,1,1]}}},{"name":"w"},{"name":"p","extras":{"mc3":{"vu15":[1,1,1,1],"preBody":true}}}]}"#;
        let doc = gltf::Gltf::from_slice(gltf.as_bytes()).unwrap();
        let ms: Vec<_> = doc.materials().map(|m| material(m).unwrap()).collect();
        assert_eq!((ms[0].layer, ms[0].vu15), (Layer::BaseColor, Some([0.5019608, 0.5019608, 0.5019608, 1.0])));
        assert_eq!((ms[1].layer, ms[1].vu15), (Layer::None, Some([1.0; 4])));
        assert_eq!(ms[2].vu15, None);
        // The pre-body block of a shell (`extras.mc3.preBody`).
        assert_eq!(ms.iter().map(|m| m.pre_body).collect::<Vec<_>>(), [false, false, false, true]);
    }

    #[test]
    fn masked_rims_may_lay_the_specular_copy() {
        // `more_chrome_wheel` whose second layer binds `__specular__` (`extras.mc3.maskedMap`); without it, `__envmap__`.
        let gltf = r#"{"asset":{"version":"2.0"},"materials":[{"name":"w","extras":{"mc3":{"kind":"rig","litScale":[1.9921875,1.9921875,1.9921875,1],"masked":[0.8,0.5,0.5,0.2],"maskedMap":"__specular__","rim":true}}}]}"#;
        let doc = gltf::Gltf::from_slice(gltf.as_bytes()).unwrap();
        let m = material(doc.materials().next().unwrap()).unwrap();
        assert!(matches!(m.layer, Layer::Rig { extra: RigPasses::Masked { texgen: [0.8, 0.5, 0.5, 0.2], specular: true, lit: false, overlay: false }, .. }), "{:?}", m.layer);
        assert!(m.rim);
        let gltf = gltf.replace(r#","maskedMap":"__specular__""#, "");
        let doc = gltf::Gltf::from_slice(gltf.as_bytes()).unwrap();
        let m = material(doc.materials().next().unwrap()).unwrap();
        assert!(matches!(m.layer, Layer::Rig { extra: RigPasses::Masked { specular: false, .. }, .. }));
    }

    #[test]
    fn overlay_sprocket_and_shiny_rims_parse_their_passes() {
        // `tex_overlay_chrome_wheel_hi_lod` (`rimOverlay`), `sprocket` (`maskedLit`), `default_shiny_rim(_no_alpha)`.
        let gltf = r#"{"asset":{"version":"2.0"},"materials":[
            {"name":"o","extras":{"mc3":{"kind":"rig","litScale":[1.9921875,1.9921875,1.9921875,1],"masked":[0.8,0.5,0.5,0.2],"rimOverlay":true,"rim":true}}},
            {"name":"s","extras":{"mc3":{"kind":"rig","litScale":[1.9921875,1.9921875,1.9921875,1],"masked":[0.8,0.5,0.5,0.2],"maskedLit":true}}},
            {"name":"a","extras":{"mc3":{"kind":"rig","litScale":[1.9921875,1.9921875,1.9921875,1],"shiny":"add","shinyMap":"__envmap__"}}},
            {"name":"b","extras":{"mc3":{"kind":"rig","litScale":[1.9921875,1.9921875,1.9921875,1],"shiny":"blend","shinyMap":"__specular__"}}},
            {"name":"w","extras":{"mc3":{"kind":"rig","litScale":[1.9921875,1.9921875,1.9921875,1],"masked":[0.8,0.5,0.5,0.2],"maskedMap":"__specular__","rimOverlay":true,"rimColour":[1,1,1,0.2]}}},
            {"name":"resources/vehicle/tire.ppf#5@5860@tire","extras":{"mc3":{"kind":"rig","litScale":[0.9921875,0.9921875,0.9921875,1],"opaque":true,"tyre":true}}}]}"#;
        let doc = gltf::Gltf::from_slice(gltf.as_bytes()).unwrap();
        let m: Vec<Material> = doc.materials().map(|m| material(m).unwrap()).collect();
        assert!(matches!(m[0].layer, Layer::Rig { extra: RigPasses::Masked { lit: false, overlay: true, specular: false, .. }, .. }));
        assert!(m[0].rim);
        assert!(matches!(m[1].layer, Layer::Rig { extra: RigPasses::Masked { lit: true, overlay: false, .. }, .. }));
        assert!(!m[1].rim);
        assert!(matches!(m[2].layer, Layer::Rig { extra: RigPasses::Shiny { no_alpha: false, specular: false, texture: None }, texgen: None, .. }));
        assert!(matches!(m[3].layer, Layer::Rig { extra: RigPasses::Shiny { no_alpha: true, specular: true, texture: None }, .. }));
        // A rim with its own colour is not the car's rim chrome but lit as it is.
        assert!(matches!(m[4].layer, Layer::Rig { extra: RigPasses::Masked { lit: true, overlay: true, specular: true, .. }, .. }) && !m[4].rim);
        assert!(matches!(m[5].layer, Layer::Rig { extra: RigPasses::Tyre, opaque: true, .. }));
        assert_eq!(m[5].fov_lod(), Some(0.5));
        // The overlay's chrome takes the car's rim colour and lift like the other rim chrome.
        let mut o = m[0].clone();
        o.set_rim_chrome([1.0, 0.5, 0.0, 0.6]);
        assert!(matches!(o.layer, Layer::Rig { extra: RigPasses::Masked { texgen: [0.8, 0.5, 0.5, 0.6], .. }, scale: [s0, _, 0.0, _], .. } if s0 == 255.0 / 128.0));
    }

    #[test]
    fn scaling_a_pass_leaves_shared_meshes_alone_in_other_passes() {
        let mat = Material { name: "m".into(), base: None, base_color: [1.0, 0.5, 1.0, 1.0], layer: Layer::None, uv_scroll: [0.0; 2], tex_matrix: None, slot: None, states: Vec::new(), pass: None, pass_after_carpaint: None, sweep: None, cull: false, rim: false, rim_insert: false, brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None };
        let mesh = Mesh { name: "a".into(), primitives: vec![Primitive { vertices: vec![], indices: vec![], material: 0 }] };
        let inst = |pass| Instance { pass, mesh: 0, transform: Mat4::IDENTITY, name: String::new(), lod: None, rim_look: 0, parts: vec![], sphere: None, pvs: None, reflected: false, states: vec![], bone: None };
        let mut s = Scene { meshes: vec![mesh], materials: vec![mat], instances: vec![inst(Pass::Opaque), inst(Pass::Additive), inst(Pass::Additive)], ..Default::default() };
        s.scale_pass_colors(Pass::Additive, [0.5, 0.5, 0.5, 1.0]);
        assert_eq!(s.instances[0].mesh, 0);
        assert_eq!(s.instances[1].mesh, s.instances[2].mesh);
        let m = s.meshes[s.instances[1].mesh].primitives[0].material;
        assert_eq!(s.materials[m].base_color, [0.5, 0.25, 0.5, 1.0]);
        assert_eq!(s.materials[0].base_color, [1.0, 0.5, 1.0, 1.0]);
    }

    #[test]
    fn missing_car_states_use_only_matching_ps2_templates() {
        let mat = |name: &str, extra| Material {
            name: name.into(), base: None, base_color: [1.0; 4],
            layer: Layer::Rig { scale: [1.0; 4], morph: false, texgen: None, tinted: false, opaque: true, extra },
            uv_scroll: [0.0; 2], tex_matrix: None, slot: None, states: vec![], pass: None,
            pass_after_carpaint: None, sweep: None, cull: false, rim: false, rim_insert: false,
            brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None,
        };
        let mut scene = Scene { materials: vec![
            mat("grill@lit_textured", RigPasses::None),
            mat("colour:chrome#__envmap__", RigPasses::None),
            mat("lamp@emissive_headlight", RigPasses::Emissive),
            mat("lamp@emissive_brakelight", RigPasses::Emissive),
            mat("custom@lit_textured", RigPasses::None),
            mat("custom@unknown", RigPasses::None),
        ], ..Default::default() };
        scene.materials[4].states.push((9, 15));
        scene.resolve_material_states(gs::RenderState::CARS);
        let m = &scene.materials;
        assert_eq!(m[0].pass, Some(Pass::TypeBlendGequal));
        assert!(m[0].states.contains(&(9, 7)) && m[0].states.contains(&(12, 1)));
        assert_eq!(m[1].pass, Some(Pass::TypeOpaque));
        for light in &m[2..4] {
            assert_eq!(light.pass, Some(Pass::TypeBlendAlways));
            assert_eq!(light.pass_after_carpaint, light.pass);
        }
        assert_eq!(m[4].states, [(9, 15)]);
        assert!(m[5].states.is_empty());
    }

    /// The right wheels' brakes are mirrored: they draw a copy wound the other way, the left ones the model itself.
    #[test]
    fn mirrored_brakes_keep_their_outer_faces() {
        let mesh = Mesh { name: "b".into(), primitives: vec![Primitive { vertices: vec![], indices: vec![0, 1, 2, 2, 1, 3], material: 0 }] };
        let inst = |name: &str, x: f32| Instance { pass: Pass::Opaque, mesh: 0, transform: Mat4::from_scale(glam::Vec3::new(x, 1.0, 1.0)), name: name.into(), lod: None, rim_look: 0, parts: vec![], sphere: None, pvs: None, reflected: false, states: vec![], bone: None };
        let brake = "resources/vehicle/brake.ppf#0";
        let mut s = Scene { meshes: vec![mesh], instances: vec![inst(brake, 1.0), inst(brake, -1.0), inst(brake, -1.0), inst("badge", -1.0)], ..Default::default() };
        s.resolve_material_states(gs::RenderState::CARS);
        assert_eq!(s.instances.iter().map(|i| i.mesh).collect::<Vec<_>>(), [0, 1, 1, 0]);
        assert_eq!(s.meshes[0].primitives[0].indices, [0, 1, 2, 2, 1, 3]);
        assert_eq!(s.meshes[1].primitives[0].indices, [0, 2, 1, 2, 3, 1]);
    }

    #[test]
    fn swept_materials_and_wheel_parts_take_the_cull() {
        let mat = |states: Vec<(u8, u32)>, sweep| Material { name: "m".into(), base: None, base_color: [1.0; 4], layer: Layer::None, uv_scroll: [0.0; 2], tex_matrix: None, slot: None, states, pass: None, pass_after_carpaint: None, sweep, cull: false, rim: false, rim_insert: false, brake: None, rider: None, vu15: None, pre_body: false, light: None, city: None };
        let window = vec![(3, 0), (4, 1), (9, 15)];
        let mesh = |material| Mesh { name: "m".into(), primitives: vec![Primitive { vertices: vec![], indices: vec![], material }] };
        let inst = |mesh, name: &str| Instance { pass: Pass::Opaque, mesh, transform: Mat4::IDENTITY, name: name.into(), lod: None, rim_look: 0, parts: vec![], sphere: None, pvs: None, reflected: false, states: vec![], bone: None };
        let mut s = Scene {
            materials: vec![mat(window.clone(), Some(5)), mat(Vec::new(), Some(0)), mat(Vec::new(), None), mat(Vec::new(), None)],
            meshes: vec![mesh(2), mesh(3)],
            instances: vec![inst(0, "resources/vehicle/rim.ppf#12"), inst(1, "grill")],
            ..Default::default()
        };
        s.resolve_material_states(gs::RenderState::CARS);
        let got: Vec<_> = s.materials.iter().map(|m| (m.pass, m.cull)).collect();
        // car_window blends culled; carpaint (no states) keeps the default pass, culled; a wheel part (no sweep) is
        // culled by the parts draw; another unswept material is not.
        assert_eq!(got, vec![(Some(Pass::TypeBlendAlways), true), (None, true), (None, true), (None, false)]);
        // After a carpaint (GU-126) car_window keeps its own ALWAYS; materials without states keep the model's pass.
        assert_eq!(s.materials.iter().map(|m| m.pass_after_carpaint).collect::<Vec<_>>(), vec![Some(Pass::TypeBlendAlways), None, None, None]);
        // `aa_trim` (ABE off, no test of its own): Cs where As ≠ 0 over the defaults, every texel after a carpaint;
        // `licenseplate` likewise blends its As = 0 texels with depth.
        let mut c = Scene { materials: vec![mat(vec![(3, 0x10144), (7, 1), (9, 7), (11, 0)], Some(3)), mat(vec![(3, 0), (9, 7)], Some(1))], ..Default::default() };
        c.resolve_material_states(gs::RenderState::CARS);
        assert_eq!(c.materials.iter().map(|m| (m.pass, m.pass_after_carpaint)).collect::<Vec<_>>(), vec![(Some(Pass::TypeSource), Some(Pass::TypeOpaque)), (Some(Pass::TypeBlend), Some(Pass::TypeBlendAlways))]);
        // The traffic's materials cull nothing.
        let mut t = Scene { materials: vec![mat(window, None)], ..Default::default() };
        t.resolve_material_states(gs::RenderState::TRAFFIC);
        assert!(!t.materials[0].cull);
    }

    fn engine_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine")
    }

    /// Against the exported data when present: a car scene with its spawn shift and a city scene with its bounds.
    #[test]
    fn exported_car_and_city_scenes_load() {
        let car = engine_dir().join("vp_350z_04.glb");
        if car.on_disk() {
            let s = Scene::load(&car).unwrap();
            assert!(!s.instances.is_empty() && !s.meshes.is_empty());
            assert!(s.spawn_shift.is_some());
            assert!(s.city_bounds.is_none());
            // R-11: `car_window` carries its second pass with the class defaults (`extras.mc3.fresnel`).
            let window = s.materials.iter().find(|m| m.name == "none@car_window").unwrap();
            assert!(matches!(window.layer, Layer::Rig { extra: RigPasses::Window { params: [0.2, 0.2, 0.9, 0.99] }, .. }), "{:?}", window.layer);
            // Its carbon fibre (wing, hood switch) at UV scale 1 (`extras.mc3.carbon`).
            let carbon = s.materials.iter().find(|m| m.name.ends_with("fx_carbon_fiber.tex@carbon_fiber")).unwrap();
            assert!(matches!(carbon.layer, Layer::Rig { opaque: true, extra: RigPasses::Carbon { uv: [1.0, 0.0] }, .. }), "{:?}", carbon.layer);
            // Its masked chrome (logo, trim): pass 2's map over pass 1's alpha (`extras.mc3.masked`), normal blend, ALWAYS.
            let logo = s.materials.iter().find(|m| m.name == "colour:masked_chrome#__logo__").unwrap();
            assert!(matches!(logo.layer, Layer::Rig { extra: RigPasses::Masked { texgen: [0.8, 0.5, 0.5, 1.0], specular: false, .. }, .. }), "{:?}", logo.layer);
            assert_eq!(logo.states, vec![(3, 0), (4, 1), (9, 15)]);
        }
        let city = engine_dir().join("tokyo_midnight_clear.glb");
        if city.on_disk() {
            let s = Scene::load(&city).unwrap();
            assert!(s.instances.len() > 1000);
            assert_eq!(s.city_bounds, Some([-1920.0, -218.84996, -1360.0, 1640.0, 514.95447, 1360.0]));
            assert!(s.instances.iter().any(|i| matches!(i.pass, Pass::Card | Pass::CardAlpha | Pass::CardReflect)));
        }
    }
}

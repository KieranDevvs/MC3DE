using MC3DE.Formats.Vehicles;
using System.Buffers.Binary;
using System.Numerics;
using MC3DE.Formats.Archives;
using MC3DE.Formats.Textures;

namespace MC3DE.Formats.Models;

/// <summary>A mesh part placed in model space, with each material's resolved texture path.</summary>
/// <param name="Pass">City render pass (GS state) for the part, or null for the default (see <see cref="CityPass"/>).</param>
/// <param name="Lod">Cars: the LOD level the part belongs to (0 high, 1 med, 2 low); null = drawn at every level (wheels).</param>
/// <param name="Pvs">Cities: the part's object in the potentially-visible set (city.md "City root" +0x1C): kind 0 an
/// instance (index into the PVS's instance array +0x08), 1 a placement (its placement array +0x0C).</param>
public sealed record ModelPart(string MeshPath, Mesh Mesh, Matrix4x4 Transform, IReadOnlyList<string?> MaterialTextures, CityPass? Pass = null, int? Lod = null, IReadOnlyList<(string Key, int Index)>? Slots = null, Vector4? Sphere = null, (int Kind, int Index)? Pvs = null, IReadOnlyDictionary<int, int>? States = null, int? Bone = null, bool Reflected = false, int Rim = 0);

/// <summary>
/// City render passes, from the instance/placement renderers' begin method (FUN_00256268) and the mesh slot each
/// geometry layer occupies (+0x14..+0x24 in 0x79FF88 instances and 0x7A0090 definitions):
/// <code>
/// Opaque   pass 0x2   ALPHA 0x0A (Cs), alpha test ALWAYS, z write       slot  +0x18 roads, ground
/// Additive pass 0x4   ALPHA 0x48 (Cs*As + Cd), ALWAYS, no z write       slot  +0x1C reflected objects (phase 4's target)
/// Decal    pass 0x8   blending off (ABE 0), ALWAYS, base alpha 0        slots +0x14 buildings, then +0x20 signs, glows
/// Blend    pass 0x40  ALPHA 0x44 (normal), test GREATER 0x37, AFAIL RGB slot  +0x24 trees, foliage
/// </code>
/// The slot of each pass is the draws' (FUN_0024C330 instances / FUN_00256FB8 placements, through FUN_0024C970(object
/// +0x2C, lod, k) = object +0x3C + k·4 + lod·0x14, i.e. tag +0x14 + k·4): pass 2 k 1, pass 4 k 2 (always LOD 0),
/// pass 8 k 0 then k 3, pass 0x40 k 4 (city.md "Render passes"; until 2026-12-14 the exporter mapped +0x14 to pass 2,
/// +0x1C to 8 and +0x20 to 4, which put the walls' alpha 0x80 under phase 4 and the glow and drew the signs into the
/// reflection target).
/// </summary>
/// Sky: the "skyhat" meshes (object 0x7A0148: +4 -> name, +0x0C count, +0x10.. meshes), drawn first around the camera.
/// SkyReflect: the skyhat's second mesh, which only the car environment map draws (FUN_00562F68, vu1.md "The
/// environment map"); the main view never draws it.
public enum CityPass { Opaque, Decal, Additive, Blend, Sky, Prop, Card, PropDefault, Water, CardAlpha, CardReflect, Overwrite, TemplateOpaque, TemplateAdditive, TemplateDecal, TemplateDecalBlend, TemplateBlend, TemplateCutout, TemplateCutoutBlend, TemplateCutoutDecal, SkyReflect, PropReflect, PropGround }

/// <summary>A model assembled from a .type at one LOD level.</summary>
public sealed record Model(string TypePath, TypeFile Type, string Lod, IReadOnlyList<ModelPart> Parts, IReadOnlyList<string> Warnings)
{
    /// <summary>Two-layer materials (when layers are not baked), keyed by the part's material texture key.</summary>
    public IReadOnlyDictionary<string, LayeredMaterial> Layers { get; init; } = new Dictionary<string, LayeredMaterial>();
    /// <summary>Material colour factors (class-2 `hdr_object` base colour, CityMaterials.TemplateTint), keyed by
    /// material texture key; exported as the material's baseColorFactor.</summary>
    public IReadOnlyDictionary<string, Vector4> Tints { get; init; } = new Dictionary<string, Vector4>();
    /// <summary>Cars: material keys drawn only by templates running VU program 15 (`cpv_distort_vtx_dc`) or 6 / 7 / 8
    /// (`noise_cn_lighttexgen_dc`, `noise_cn_pointlight_dc`, `noise_pointlight_dc`: the same vertex loop), whose colour is the `lighting dir` rig × the material colour,
    /// not a vertex colour (vu1.md program 15).</summary>
    /// <remarks>Value: the lit colour's scale (x, y, z) and alpha (w) from the template's first pass: mem 42 = basecolor ×
    /// (1 for `texcombine modulate2x`, 128 / 255 otherwise) (vu1.md "Lighting"), so rgb scale = basecolor / 128 or
    /// / 255, alpha = ((a + 1) >> 1) / 128. `texcombine` is only shader byte +0x12, which the bind FUN_002B1BA0 makes state
    /// 0x2D (0x70000114): 2 (modulate2x) keeps mem 42, every other value (decal 0, modulate 1, …) scales it by 128 / 255;
    /// every texture's TEX0 is MODULATE (customisation.md), so `decal` is lit like `modulate`.</remarks>
    public IReadOnlyDictionary<string, Vector4> RigLit { get; init; } = new Dictionary<string, Vector4>();
    /// <summary>Rig-lit material keys drawn by VU program 10 (<c>specular2_dc</c>), which runs the carpaint morph stage
    /// (vu1.md): their vertices deform with the damage zones like the carpaint's.</summary>
    public IReadOnlySet<string> Morph { get; init; } = new HashSet<string>();
    /// <summary>Rig-lit material keys drawn by the base renderer's lit branch (VU program 1, 0x25C; vu1.md "Program 1"),
    /// whose colour also takes the vertex colour: min(rig, 1) × (+128 bytes / 255) × mem 42. Exported as
    /// `extras.mc3.cpv`.</summary>
    public IReadOnlySet<string> VertexColour { get; init; } = new HashSet<string>();
    /// <summary>Rig-lit material keys whose templates' single pass writes Cs whatever the alpha (`ps2blend 0 0 As Cs 0`,
    /// alphafunc always: `black_matte`, `carbon_fiber`): drawn opaque, the texture and basecolor alpha unused.</summary>
    public IReadOnlySet<string> Opaque { get; init; } = new HashSet<string>();
    /// <summary>Cars: preview-colour material keys whose template binds only runtime texture slots (`__logo__`,
    /// `__licenseplate__`, `__envmap__`, …: resolved per car by FUN_003B5C50, GU-12), with those slot names in
    /// binding order; exported as `extras.mc3.slot` (the first) so the engine can bind the car's own image.</summary>
    public IReadOnlyDictionary<string, IReadOnlyList<string>> Slots { get; init; } = new Dictionary<string, IReadOnlyList<string>>();
    /// <summary>Cars: slot keys bound to the paint map (`__metalflake__`) by `aa_trim` / `carpaint_novinyl`, with their
    /// `texgen reflect` (mem 53.x, scale, slide, ambient lift; CarDefinition.MetalflakeTexgen); exported as
    /// `extras.mc3.texgen`.</summary>
    public IReadOnlyDictionary<string, Vector4> Texgen { get; init; } = new Dictionary<string, Vector4>();
    /// <summary>Cars: `carpaint_novinyl` slot keys whose second pass layer binds `__envmap__` (every pack's, GU-12):
    /// pass 2 (program 7 `noise_cn_pointlight_dc`, `lighting none`, `texgen reflect` as pass 1, `texture %1`,
    /// `modulate2x`, basecolor 255, normal blend) lays the map × 255 / 128 over pass 1 by its alpha × ⌊128 · F⌋ / 128,
    /// F = clamp((n_c.w + 1) · 0.99, 0.2, 0.9): the class setup FUN_003B6FF0 → FUN_003B5FF0 uploads mem 53 = the
    /// registry's (CarPaintEnvScale, FresnelMin, FresnelMax, FresnelScale), unhalved, whose defaults FUN_003B6EA8
    /// registers as (0, 0.2, 0.9, 0.99) and which no car pack sets. Exported as `extras.mc3.paintFresnel`.</summary>
    public IReadOnlySet<string> PaintFresnel { get; init; } = new HashSet<string>();
    /// <summary>Cars: `rubber` keys whose second pass layer binds a map (GU-172), value = whether it is `__specular__`
    /// (every such instance's) rather than `__envmap__`. The class (vtable 0x62F520) draw FUN_003B81B0 uploads mem 53 =
    /// (0, 0.8, 1, 1); pass 2 (program 7, `lighting none`, `texgen reflect` scale / slide 0.5, `modulate`, basecolor
    /// 127 127 127 255, `blendset normal`) lays the map × ⌊127 · 128 / 255⌋ / 128 = 63 / 128 over pass 1 by its alpha ×
    /// ⌊128 · clamp(n_c.w + 1, 0.8, 1)⌋ / 128. Exported as `extras.mc3.rubber`.</summary>
    public IReadOnlyDictionary<string, bool> Rubber { get; init; } = new Dictionary<string, bool>();
    /// <summary>The tyres' keys (`tire`, class 0x1F, vtable 0x62E9C0; <see cref="TyreParts"/>), whose second pass adds
    /// `__specular__` by the texel alpha (vu1.md "The tyre class"). Exported as `extras.mc3.tyre`.</summary>
    public IReadOnlySet<string> Tyre { get; init; } = new HashSet<string>();
    /// <summary>Cars: the emissive light keys (`emissive_headlight` / `_brakelight` / `_taillight` / `_reverselight`,
    /// `player_taillight`; program 10 `specular2_dc`, GU-172) whose texture 1 is `__envmap__`. Their class setups
    /// (FUN_003C2200 / FUN_003C15F0 / FUN_003C0980 / FUN_003C0FA0) upload mem 52 = (127, 127, 127, 255) and mem 53 =
    /// DAT_00618960 = (0.8, 0.2, 0.8, 1) and texture 1's registers (ALPHA 0x44, FRAME alpha masked), so program 10's
    /// pass 2 lays the map at 0.5 · (0.8 · clip.xy + n_c.xy) + 0.5 × 127 / 128 by its alpha × ⌊255 · clamp(n_c.w + 1,
    /// 0.2, 0.8)⌋ / 128 over pass 1, when mem 40.x bit 0 is set (the car draw's, as for carbon fibre: GU-126). Exported
    /// as `extras.mc3.emissive`.</summary>
    public IReadOnlySet<string> Emissive { get; init; } = new HashSet<string>();
    /// <summary>Cars: the keys whose class setup reads the car's light levels from the shader registry each draw
    /// (GU-172): `headlight`, `taillight`, `brakelight`, `reverselight`, `thirdbrake`, `glassHeadlight` /
    /// `glassBrakelight` (`colored_glass`'s light mode), `chromeHeadlight` (`chrome headlight`) and `coplight` /
    /// `coplightLeft` / `coplightRight` (the `emissive_coplight_*` lenses). Exported as
    /// `extras.mc3.light`; the engine writes the lit colour and ambient lift.</summary>
    public IReadOnlyDictionary<string, string> Lights { get; init; } = new Dictionary<string, string>();
    /// <summary>Cars: `colored_glass` keys whose second pass layer binds `__envmap__` (GU-172). The class setup
    /// FUN_003B73B8 uploads mem 53 = DAT_00618970 = (0.9, 0.123, 1, 1.5) (read-only); pass 2 (program 7, `lighting
    /// none`, a fresh pass's `modulate`, its own basecolor 255 = neutral, so mem 42 = (128, 128, 128, 128); `blendset
    /// normal`; `alphafunc greaterequal` 127 with `failalpha rgbonly`, which drops only the alpha and depth writes)
    /// lays the map × 1 over pass 1 by its alpha × ⌊128 · clamp((n_c.w + 1) · 1.5, 0.123, 1)⌋ / 128 at 0.5 · (0.9 ·
    /// clip.xy + n_c.xy) + 0.5. Exported as `extras.mc3.glassMap`.</summary>
    public IReadOnlySet<string> GlassMap { get; init; } = new HashSet<string>();
    /// <summary>Cars: `car_window` keys whose instances bind `__envmap__` as texture 1, with the class's mem 53 parameters
    /// (`WinFresnelEnvScale`, `WinFresnelMin`, `WinFresnelMax`, `WinFresnelScale`, unhalved;
    /// <see cref="CarDefinition.ReadWindowFresnel"/>): VU program 10's second pass lays the map over the glass
    /// (vu1.md "`specular2_dc`"). Exported as `extras.mc3.fresnel` (R-11).</summary>
    public IReadOnlyDictionary<string, Vector4> WindowFresnel { get; init; } = new Dictionary<string, Vector4>();
    /// <summary>Cars: `carbon_fiber` keys whose instances bind (`fx_carbon_fiber`, `__specular__`, `__envmap__`), with
    /// pass 1's mem 52 UV scale and offset (<see cref="CarDefinition.CarbonUvScale"/>): VU program 12 draws the three
    /// passes (vu1.md "`carbon_fiber_dc`"). Exported as `extras.mc3.carbon` (R-11).</summary>
    public IReadOnlyDictionary<string, Vector2> Carbon { get; init; } = new Dictionary<string, Vector2>();
    /// <summary>Cars: `masked_chrome` keys whose instances' pass 2 binds `__envmap__` (<see
    /// cref="CarDefinition.SecondLayerTextures"/>), with the class setup's texgen (mem 53.x, the template's scale, slide,
    /// the ambient lift; <see cref="CarDefinition.ChromeSetup"/>): pass 1 writes texture %0's alpha only, pass 2 lays the
    /// lit map × the chrome colour over the frame by it (vu1.md "`masked_chrome`"). Exported as `extras.mc3.masked`.</summary>
    public IReadOnlyDictionary<string, Vector4> MaskedChrome { get; init; } = new Dictionary<string, Vector4>();
    /// <summary>Cars: the <see cref="MaskedChrome"/> keys whose second pass lays `__specular__` (the map's 64 × 64 copy)
    /// instead of `__envmap__` (`rim.ppf`'s `more_chrome_wheel` instances whose second layer binds it, R-13),
    /// `extras.mc3.maskedMap`.</summary>
    public IReadOnlySet<string> MaskedSpecular { get; init; } = new HashSet<string>();
    /// <summary>Cars: the <see cref="MaskedChrome"/> keys whose pass 2 colours with the object rig lifted by the texgen's
    /// ambient lift (VU program 6's texgen, rig-lit) though they are not rim chrome: `sprocket` (class vtable 0x62ED38,
    /// draw FUN_003BA780). Exported as `extras.mc3.maskedLit` (R-13).</summary>
    public IReadOnlySet<string> MaskedLit { get; init; } = new HashSet<string>();
    /// <summary>Cars: the rims' `tex_overlay_chrome_wheel_hi_lod` keys (<see cref="MaskedChrome"/> keys on the rim's own
    /// texture): pass 1 is the hi-lod chrome of the map through program 17, pass 2 the texture on the base renderer's
    /// unlit branch (a fresh pass: `texgen passthru`, `texsrc 0`, microcode 0) × the inherited `basecolor` (the rim
    /// colour) under `modulate`, normal-blended, rgb only. Exported as `extras.mc3.rimOverlay` (R-13).</summary>
    public IReadOnlySet<string> RimOverlay { get; init; } = new HashSet<string>();
    /// <summary>Cars: the rims' `default_shiny_rim` (false) / `default_shiny_rim_no_alpha` (true) keys (class 0x62F3C0,
    /// draw FUN_003BB378, mem 53 = (0.8, 0.2, 0.8, 1)), value = whether pass 2 lays `__specular__` instead of
    /// `__envmap__`: pass 1 the rig-lit texture, pass 2 the map through program 11's texgen. Exported as
    /// `extras.mc3.shiny` ("add" / "blend") and `extras.mc3.shinyMap` (R-13).</summary>
    public IReadOnlyDictionary<string, (bool NoAlpha, bool Specular)> ShinyRim { get; init; } = new Dictionary<string, (bool, bool)>();
    /// <summary>`default_shiny` keys whose pass 2 lays a texture instead of a map (the pumpkin head's
    /// `fx_rider_vinyl_dot`), value = that texture's key. Exported as `extras.mc3.shinyTexture`.</summary>
    public IReadOnlyDictionary<string, string> ShinyTexture { get; init; } = new Dictionary<string, string>();
    /// <summary>Cars: per material key, the render states of its shader instances' first pass (the pack's compiled
    /// list, <see cref="CarDefinition.ReadShaderStates"/>, ids 0, 3, 4, 5, 7, 9, 11, 12) for keys whose instances all
    /// run a single-pass template and agree; exported as the material's `extras.mc3.states` (R-08).</summary>
    public IReadOnlyDictionary<string, IReadOnlyDictionary<int, int>> MaterialStates { get; init; } = new Dictionary<string, IReadOnlyDictionary<int, int>>();
    /// <summary>Cars: per material key, its shader instances' draw bucket (<see cref="CarDefinition.ReadShaderBuckets"/>),
    /// the model draw sweep that draws it, for keys whose instances agree; exported as `extras.mc3.sweep` (R-08).</summary>
    public IReadOnlyDictionary<string, int> MaterialSweeps { get; init; } = new Dictionary<string, int>();
    /// <summary>Material keys drawn by the `ambient_body` shader class (0x2E), whose base colour is the instance's
    /// `ambientBodyColor` parameters (the traffic cars' paint and fade); exported as `extras.mc3.kind` = basecolor.</summary>
    public IReadOnlySet<string> BaseColor { get; init; } = new HashSet<string>();
    /// <summary>`.type` models: material keys whose template's first pass runs VU program 15 (`cpv_distort_vtx_dc`:
    /// the traffic's `ambient_body`, `ambient_emissive_brakelight` and `lit_textured_damage_noHDR`), which reads no
    /// vertex colour: its colour is ftoi0(min(rig, 1) × mem 42) and its alpha ftoi0(mem 42.w) (vu1.md program 15).
    /// Value: mem 42 in PS2 units (1 = 0x80) as the template's first pass makes it (<see cref="Program15Scale"/>), which
    /// the engine multiplies by the instance colour. Exported as `extras.mc3.vu15` (GU-125).</summary>
    public IReadOnlyDictionary<string, Vector4> Program15 { get; init; } = new Dictionary<string, Vector4>();
    /// <summary>`.type` models: the <see cref="Program15"/> keys drawn before the shell's first `ambient_body` /
    /// `emissive_headlight` with no `basecolor` of their own (`ambient_emissive_brakelight`'s first block on eight
    /// shells): on the first car the traffic draw draws they see the begin's basecolor 0x00FFFFFF, mem 42 alpha 0
    /// (models.md "Material render states"). Exported as `extras.mc3.preBody` (GU-125).</summary>
    public IReadOnlySet<string> PreBody { get; init; } = new HashSet<string>();
    /// <summary>Cars: the wheel rims' chrome keys (`rim.ppf`'s `more_chrome_wheel_hi_lod` / `_aa` through VU program 17,
    /// `more_chrome_wheel`'s pass 2), whose colour and ambient lift are the car's `rim_chrome_color_r..a`: the car update
    /// FUN_002FC880 writes the carcfg's `RimChromecolor` (car +0x1310) there every frame (FUN_002F7D10), so the engine
    /// replaces the exported class defaults (1, 1, 1, 0.2) with it. Exported as `extras.mc3.rim` (R-13).</summary>
    public IReadOnlySet<string> RimChrome { get; init; } = new HashSet<string>();
    /// <summary>Cars: rim chrome keys whose shader instance sets its own colour (r, g, b, lift), which its class draw
    /// uses in place of the car's `RimChromecolor` (CarDefinition.RimOwnColour); exported as `extras.mc3.rimColour` (GU-127).</summary>
    public IReadOnlyDictionary<string, Vector4> RimOwnColour { get; init; } = new Dictionary<string, Vector4>();
    /// <summary>Cars: the rims' `davin_speed_reflector_insert` keys, whose `basecolor` the class draw FUN_003BD7E0 sets from
    /// `rim_insert_color_r..a` (class defaults (1, 0.1, 0.1, 1), exported): the car update FUN_002FC880 writes the
    /// carcfg's `RimInsertColor` (car +0x1330) there every frame (FUN_002F7D90), so the engine replaces them. Exported
    /// as `extras.mc3.rimInsert` (R-13).</summary>
    public IReadOnlySet<string> RimInsert { get; init; } = new HashSet<string>();
    /// <summary>Cars: `brake.ppf`'s shader classes (GU-169): `caliper` (`brake_caliper`, the car's caliper colour),
    /// `rotor` (`brake_rotor`) and `bikeRotor` (`bike_brake_rotor`), which glow with the brake temperature. Exported as
    /// `extras.mc3.brake`.</summary>
    public IReadOnlyDictionary<string, string> Brakes { get; init; } = new Dictionary<string, string>();
    /// <summary>Cars: `brake_caliper`'s second pass texture (`fx_rider_vinyl_dot`), `extras.mc3.dot`.</summary>
    public const string CaliperDot = "texture/fx_rider_vinyl_dot.tex";
    /// <summary>Material keys drawn with the city water shader (`water.shadert`, city.md "Water").</summary>
    public IReadOnlySet<string> WaterMaterials { get; init; } = new HashSet<string>();
    /// <summary>Light-card UV scroll speeds (per second; CityMaterials.CardScroll), keyed by material texture key.</summary>
    public IReadOnlyDictionary<string, Vector2> UvScroll { get; init; } = new Dictionary<string, Vector2>();
    /// <summary>Materials that turn to the camera (`CityShaderKind.Card`, FUN_005971C0).</summary>
    public IReadOnlySet<string> Billboards { get; init; } = new HashSet<string>();
    /// <summary>`city_texanimation` materials: frames per second and the texture keys (FUN_00597958).</summary>
    public IReadOnlyDictionary<string, (float Rate, IReadOnlyList<string> Keys)> TextureFrames { get; init; } = new Dictionary<string, (float, IReadOnlyList<string>)>();
    /// <summary>Car placement offset along the local z (metres; <see cref="CarDefinition.ReadSpawnShift"/>), cars only.</summary>
    public float? SpawnShift { get; init; }
    /// <summary>Cars: the drop shadow quad (`neonglow.mesh`, shadows.md "Car drop shadow"): x, y, z, u, v per triangle
    /// corner in the shadow bone's space.</summary>
    public float[]? DropShadow { get; init; }
    /// <summary>Driving-rumble scale / low / high (<see cref="CarDefinition.ReadDrivingRumble"/>), cars only.</summary>
    public float[]? DrivingRumble { get; init; }
    /// <summary>Impact shake duration / amplitude min and max (<see cref="CarDefinition.ReadImpactShake"/>), cars only.</summary>
    public float[]? ImpactShake { get; init; }
    /// <summary>Cars: the LOD rule: the four switch distances (<see cref="CarDefinition.ReadLodDistances"/>), then the
    /// lodgroup's centre (x, y, z) and radius (<see cref="CarDefinition.ReadLodSphere"/>).</summary>
    public float[]? LodRule { get; init; }
    /// <summary>Cars: the body parts with a slot table entry but no mesh (the '81 Z28's `msplr1_…` draws no spoiler).</summary>
    public List<(string Key, int Index, string Node)>? EmptyParts { get; init; }
    /// <summary>Cars: the exhaust outlet frames (tag → rest-pose bone matrix in car space).</summary>
    public IReadOnlyDictionary<string, System.Numerics.Matrix4x4>? Exhausts { get; init; }

    /// <summary>Cars: FUN_002ED808's outlet rule inputs: the variant count (model +0x3194), the side-exhaust flag
    /// (+0x3198) and the side list counts (+0x1710); the side lists' bones are in <see cref="Exhausts"/> as
    /// `side&lt;s&gt;_exhaust&lt;k&gt;`.</summary>
    public int[]? ExhaustRule { get; init; }
    /// <summary>Cars: the camera volumes (kind, planes as n.x, n.y, n.z, d) and the bound pop-up headlight index
    /// (CarDefinition.ReadCameraVolumes, R-27).</summary>
    public IReadOnlyList<(int Kind, float[] Planes)>? CameraVolumes { get; init; }
    public int? PopupBound { get; init; }
    /// <summary>Cars: the wheel bone positions gated by the camera volume kinds 18..21 (CarDefinition.ReadVolumeWheels).</summary>
    public Vector3?[]? VolumeWheels { get; init; }
    /// <summary>Cars: the skeleton (CarDefinition.ReadSkeleton): each bone's parent (−1 for the root) and rest local
    /// matrix (FUN_00240040(rotation) with the offset as its translation), for the car update's bone posing (R-19).</summary>
    public IReadOnlyList<(int Parent, Matrix4x4 Local)>? Skeleton { get; init; }
    /// <summary>Cars: the tables FUN_002FC880's bone writers read (CarDefinition.ReadBoneRig, R-19).</summary>
    public CarBoneRig? BoneRig { get; init; }
    /// <summary>Cars: the bone of each <see cref="Exhausts"/> tag.</summary>
    public IReadOnlyDictionary<string, int>? ExhaustBones { get; init; }

    /// <summary>City bounds from the resident city root (+0x238 min, +0x244 max, x/y/z), cities only: FUN_002580B0
    /// returns them for city index 3 (Tokyo) as the HUD map rectangle; the other cities use built-in tables.</summary>
    public float[]? CityBounds { get; init; }
}

/// <summary>A second texture layer for a material: how it combines (see CityShaderBake) and its texture key.</summary>
public sealed record LayeredMaterial(CityShaderKind Kind, string LayerTexture, Vector4 Tint, Vector2 LayerScale);

/// <summary>Builds models from ASSETS.DAT: resolves meshes, skeleton bones and textures by name.</summary>
public sealed class ModelLoader
{
    private readonly IGameArchive _archive;
    private readonly Dictionary<string, ArchiveEntry> _byPath;
    private readonly ILookup<string, ArchiveEntry> _byFileName;

    /// <summary>
    /// Bake two-layer city shaders into one texture (for renderers without multi-texturing, e.g. the WPF viewer).
    /// When false, materials keep the base texture and <see cref="Model.Layers"/> describes the layer.
    /// </summary>
    public bool BakeCityLayers { get; set; } = true;

    /// <summary>The colour table of the last city loaded (`.pck:city`), for its garage prop library (city.md).</summary>
    public IReadOnlyList<Vector4>? LastCityColours { get; private set; }

    /// <summary>TEXTURE.DAT, for streamed city textures (optional).</summary>
    public IGameArchive? TextureArchive { get; set; }

    public ModelLoader(IGameArchive archive)
    {
        _archive = archive;
        var files = archive.Entries.Where(e => !e.Name.EndsWith('/')).DistinctBy(e => e.Name, StringComparer.OrdinalIgnoreCase).ToList();
        _byPath = files.ToDictionary(e => e.Name, StringComparer.OrdinalIgnoreCase);
        _byFileName = files.ToLookup(e => Path.GetFileName(e.Name), StringComparer.OrdinalIgnoreCase);
    }

    /// <summary>All .type files: the models available to load.</summary>
    public IEnumerable<string> ModelPaths => _byPath.Keys.Where(k => k.EndsWith(".type", StringComparison.OrdinalIgnoreCase)).Order(StringComparer.Ordinal);

    /// <summary>Every file path in the archive.</summary>
    public IEnumerable<string> AllPaths => _byPath.Keys;

    public byte[] ReadFile(string path) => _archive.Read(_byPath[path]);

    public bool Exists(string path) => _byPath.ContainsKey(path);

    private readonly Dictionary<string, DaveArchive> _packages = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>Opens a nested car package (vp_*.dat) from the main archive, cached.</summary>
    public DaveArchive Package(string packagePath)
    {
        lock (_packages)
        {
            if (!_packages.TryGetValue(packagePath, out var pkg))
                _packages[packagePath] = pkg = DaveArchive.Open(ReadFile(packagePath));
            return pkg;
        }
    }

    /// <summary>Car packages (vp_*.dat) in the main archive.</summary>
    public IEnumerable<string> PackagePaths => _byPath.Keys
        .Where(k => k.StartsWith("vp_", StringComparison.OrdinalIgnoreCase) && k.EndsWith(".dat", StringComparison.OrdinalIgnoreCase))
        .Order(StringComparer.Ordinal);

    /// <summary>
    /// Loadable meshes in a car package: each part "vp_x.dat:part.mesh.pck", and each mesh embedded in the
    /// car definitions (body shell etc.) as "vp_x.dat:vp_x.pck@0x1ba40".
    /// </summary>
    public IEnumerable<string> PartPaths(string packagePath)
    {
        var pkg = Package(packagePath);
        foreach (var e in pkg.Entries.DistinctBy(e => e.Name))
        {
            if (e.Name.EndsWith(".mesh.pck", StringComparison.OrdinalIgnoreCase))
                yield return $"{packagePath}:{e.Name}";
            else if (e.Name.EndsWith(".pck", StringComparison.OrdinalIgnoreCase))
                foreach (int h in PckMesh.FindEmbedded(pkg.Read(e)))
                    yield return $"{packagePath}:{e.Name}@0x{h:x}";
        }
    }

    public Model Load(string typePath, string lod = "high")
    {
        int hash = typePath.IndexOf(".ppf#", StringComparison.OrdinalIgnoreCase);
        if (hash > 0) return LoadSlot(typePath[..(hash + 4)], int.Parse(typePath[(hash + 5)..]));
        if (typePath.EndsWith(".pck:city", StringComparison.OrdinalIgnoreCase)) return LoadCity(typePath[..^5]);
        if (typePath.EndsWith(".pck:prop", StringComparison.OrdinalIgnoreCase)) return LoadProp(typePath[..^5]);
        if (typePath.EndsWith(".pck:props", StringComparison.OrdinalIgnoreCase)) return LoadPropLibrary(typePath[..^6]);
        if (typePath.EndsWith(".mod", StringComparison.OrdinalIgnoreCase)) return LoadMod(typePath);
        int colon = typePath.IndexOf(".dat:", StringComparison.OrdinalIgnoreCase);
        if (colon > 0)
        {
            string pkg = typePath[..(colon + 4)], rest = typePath[(colon + 5)..];
            return rest is "car" or "rims" ? LoadCar(pkg, rest == "rims") : LoadPart(pkg, rest);
        }
        var warnings = new List<string>();
        var type = TypeFile.Read(ReadFile(typePath));
        string dir = DirectoryOf(typePath);

        Skeleton? skel = null;
        if (type.Skeleton is { } skelName && Exists(dir + skelName))
            skel = Skeleton.Read(ReadFile(dir + skelName));

        var level = type.Lods.FirstOrDefault(l => l.Name.Equals(lod, StringComparison.OrdinalIgnoreCase) && l.Parts.Count > 0)
                    ?? type.Lods.FirstOrDefault(l => l.Parts.Count > 0);
        var parts = new List<ModelPart>();
        if (level is null) return new Model(typePath, type, lod, parts, ["No LOD level with meshes."]);
        var baseColor = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var program15 = new Dictionary<string, Vector4>(StringComparer.OrdinalIgnoreCase);
        var preBody = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        // GU-125: the traffic begin's basecolor 0x00FFFFFF holds until the car's first `ambient_body` (FUN_003B8D00
        // leaves 0x80FFFFFF) or `emissive_headlight` (FUN_003C2838 ends in FUN_003C28F8) in draw order (the lodgroup's
        // sub-meshes, each mesh's materials in `.mesh` order: FUN_002A7EF8, FUN_002A8F50 / FUN_002A98C8).
        bool window = true;

        foreach (var part in level.Parts)
        {
            string meshPath = dir + part.Mesh;
            if (!Exists(meshPath)) { warnings.Add($"Missing mesh {meshPath}"); continue; }
            Mesh mesh;
            try { mesh = Mesh.Read(ReadFile(meshPath)); }
            catch (Exception ex) when (ex is InvalidDataException or NotSupportedException or FormatException)
            {
                warnings.Add($"{meshPath}: {ex.Message}");
                continue;
            }
            var transform = skel is not null && part.Bone < skel.Bones.Count ? skel.WorldTransform(part.Bone) : Matrix4x4.Identity;
            var textures = mesh.Materials
                .Select(m => m.ShaderIndex < type.Shaders.Count ? type.Shaders[m.ShaderIndex].MainTexture : null)
                .Select(t => t is null ? null : ResolveTexture(dir, t, warnings))
                .ToList();
            // `ambient_body` (shader class 0x2E, vtable 0x62F788): its draw setup FUN_003B8BD8 makes the GS base colour
            // from the instance's `ambientBodyColorR/G/B/A` parameters, which the traffic draw sets per car (traffic.md,
            // GU-114). Such materials get their own key (aliasing the texture) so the engine can colour them alone.
            for (int k = 0; k < mesh.Materials.Count; k++)
            {
                int si = mesh.Materials[k].ShaderIndex;
                if (si >= type.Shaders.Count || textures[k] is not { } tex) continue;
                if (!Path.GetFileNameWithoutExtension(type.Shaders[si].Shader).Equals("ambient_body", StringComparison.OrdinalIgnoreCase)) continue;
                string key = tex + "#ambient_body";
                if (!_slotTextures.ContainsKey(key) && LoadTexture(tex) is { } t) _slotTextures[key] = t;
                textures[k] = key;
                baseColor.Add(key);
            }
            // VU program 15 (`ps2microcode cpv_distort_vtx_dc`) reads no vertex colour (GU-125): such materials get their
            // own key (`#vu15`, aliasing the texture, unless already `ambient_body`'s) so a texture shared with another
            // template (the shells' `va_*_share` under `emissive_headlight`) keeps that template's vertex colour.
            // GU-125: a material drawn while the traffic begin's basecolor 0x00FFFFFF still holds (`window`) whose
            // template sets no basecolor of its own takes mem 42 alpha 0 on the one car that opens the window (the first
            // drawn, models.md "Material render states"): such a program-15 material gets its own key (`#prebody`,
            // Model.PreBody) so the engine can draw that car's copy with As = 0. The drop shadow (pass 0x10) is not in it.
            for (int k = 0; k < mesh.Materials.Count; k++)
            {
                int si = mesh.Materials[k].ShaderIndex;
                if (si >= type.Shaders.Count) continue;
                string template = Path.GetFileNameWithoutExtension(type.Shaders[si].Shader);
                bool closes = template is "ambient_body" or "emissive_headlight";
                bool inWindow = window && !closes && template != "ambient_shadow" && !TemplateSetsBasecolor(template);
                if (closes) window = false;
                if (textures[k] is not { } tex) continue;
                var first = TemplateFirstPass(template);
                if (first.Program != "cpv_distort_vtx_dc" || TemplateStatesOf(template) is { MultiPass: true })
                {
                    if (inWindow) warnings.Add($"{meshPath}: material {k} ({template}) is drawn before the body at base alpha 0, not ported (GU-125)");
                    continue;
                }
                bool body = baseColor.Contains(tex);
                string key = body ? tex : tex + (inWindow ? "#vu15#prebody" : "#vu15");
                if (!body && !_slotTextures.ContainsKey(key) && LoadTexture(tex) is { } t) _slotTextures[key] = t;
                textures[k] = key;
                program15[key] = Program15Scale(first, body);
                if (inWindow && !body) preBody.Add(key);
            }
            // Materials whose template draws opaquely (TemplateStates.IsOpaque) get their own Opaque part; the rest
            // keep the default pass, split by their template's first-pass render states (exported as
            // `extras.mc3.states`, which the engine resolves over the drawing renderer's state, R-08).
            var passes = mesh.Materials.Select(m => m.ShaderIndex < type.Shaders.Count && TemplateOpaque(type.Shaders[m.ShaderIndex].Shader, mesh, m) ? CityPass.Opaque : (CityPass?)null).ToList();
            var states = mesh.Materials.Select((m, k) => passes[k] is null && m.ShaderIndex < type.Shaders.Count ? StatesOrNull(TemplateStatesOf(type.Shaders[m.ShaderIndex].Shader)) : null).ToList();
            string Signature(int k) => (passes[k]?.ToString() ?? "") + "|" + (states[k] is { } st ? string.Join(",", st.Select(e => $"{e.Key}={e.Value}")) : "");
            if (passes.All(p => p is null) && states.Select((_, k) => Signature(k)).Distinct().Count() == 1)
                parts.Add(new ModelPart(meshPath, mesh, transform, textures, States: states.FirstOrDefault()));
            else
                // One part per run of materials with one signature, so the parts keep the `.mesh` draw order (GU-125:
                // `va_civic_sh`'s second brake block draws after its body, not with the first before it).
                foreach (var g in SignatureRuns(mesh.Materials.Count, Signature))
                    parts.Add(new ModelPart(meshPath, new Mesh { Vertices = mesh.Vertices, Materials = g.Select(k => mesh.Materials[k]).ToList() },
                        transform, g.Select(k => textures[k]).ToList(), passes[g[0]], States: states[g[0]]));
        }
        // The `glow_*` bone tags (the traffic models' lamps, FUN_0021F98C), as locators at the bones' rest transforms; a
        // bone whose name ends in a one-letter suffix (`coplight0_r`) also goes out as `<tag>_<letter>` (the colour test
        // reads the bone name's last two characters).
        Dictionary<string, Matrix4x4>? glows = null;
        if (skel is not null)
        {
            foreach (var (tag, bone) in type.BoneTags.Where(t => t.Key.StartsWith("glow_") && t.Value >= 0 && t.Value < skel.Bones.Count))
            {
                glows ??= new();
                var m = skel.WorldTransform(bone);
                glows[tag] = m;
                string name = skel.Bones[bone].Name;
                if (name.Length >= 2 && name[^2] == '_' && char.IsLetter(name[^1])) glows[tag + name[^2..]] = m;
            }
        }
        return new Model(typePath, type, level.Name, parts, warnings) { Exhausts = glows, BaseColor = baseColor, Program15 = program15, PreBody = preBody };
    }

    /// <summary>Material indices 0..count − 1 split into runs of consecutive indices with the same signature, in order.</summary>
    public static List<List<int>> SignatureRuns(int count, Func<int, string> signature)
    {
        var runs = new List<List<int>>();
        for (int k = 0; k < count; k++)
        {
            if (runs.Count == 0 || signature(runs[^1][0]) != signature(k)) runs.Add([]);
            runs[^1].Add(k);
        }
        return runs;
    }

    /// <summary>Whether a template's first pass has a `basecolor` line of its own (its draw replays and restores it,
    /// so it does not see the renderer's base colour; models.md "Material render states").</summary>
    private bool TemplateSetsBasecolor(string template)
    {
        string name = template.EndsWith(".shadert", StringComparison.OrdinalIgnoreCase) ? template : template + ".shadert";
        if (_templateBasecolor.TryGetValue(name, out bool set)) return set;
        set = false;
        if (Exists("shaderlib/" + name))
        {
            bool ps2 = false;
            foreach (var raw in System.Text.Encoding.Latin1.GetString(ReadFile("shaderlib/" + name)).Split((char)10))
            {
                var line = raw.Trim();
                var w = line.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
                if (line.StartsWith("#if PS2", StringComparison.Ordinal)) ps2 = true;
                else if (line.StartsWith("#else", StringComparison.Ordinal) || line.StartsWith("#endif", StringComparison.Ordinal)) ps2 = false;
                else if (!ps2 || w.Length == 0 || line.StartsWith(';')) continue;
                else if (w[0] == "nextpass") break;
                else if (w[0] == "basecolor") { set = true; break; }
            }
        }
        return _templateBasecolor[name] = set;
    }

    private readonly Dictionary<string, bool> _templateBasecolor = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>GU-125: mem 42 of a program-15 `.type` pass in PS2 units (1 = 0x80), before the instance colour: the
    /// state replay FUN_002AD1D8 makes it basecolor × the instance colour (a neutral 0x80FFFFFF side takes the other as
    /// is), rgb × 1 under `texcombine modulate2x`, else × 128 / 255, alpha (a + 1) >> 1 (vu1.md "Lighting"). A template
    /// without a `basecolor` line keeps the renderer's: the traffic begin's 0x00FFFFFF until the first car's body,
    /// 0x80FFFFFF after it (models.md "Material render states"), i.e. 255 / alpha 255 here, the window aside (GU-125).
    /// `ambient_body`'s class (FUN_003B8BD8) writes the base colour from the instance's paint, which the engine carries
    /// as the instance colour in units of 0x80: its scale is the texcombine factor alone, with alpha 1.</summary>
    public static Vector4 Program15Scale((string? Program, string TexCombine, int R, int G, int B, int A) pass, bool ambientBody)
    {
        float k = pass.TexCombine == "modulate2x" ? 1f : 128f / 255f;
        if (ambientBody) return new Vector4(k, k, k, 1f);
        return new Vector4(pass.R * k / 128f, pass.G * k / 128f, pass.B * k / 128f, ((pass.A + 1) >> 1) / 128f);
    }

    private readonly Dictionary<string, TemplateStates?> _templateStates = new(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, (string? Program, string TexCombine, int R, int G, int B, int A)> _templatePasses = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>GU-172: which of the car's light levels a shader instance's class setup reads (<see cref="Model.Lights"/>).
    /// The factory FUN_003B3800 gives the `player_*` light templates the `emissive_*` classes.</summary>
    static string? LightOf(byte[] data, string template, int index, IReadOnlyDictionary<int, (int R, int G, int B, int A, int Mode)> glass) => template switch
    {
        "emissive_headlight" => "headlight",
        "emissive_taillight" or "player_taillight" => "taillight",
        "emissive_brakelight" or "player_brakelight" => "brakelight",
        "emissive_reverselight" or "player_reverselight" => "reverselight",
        "emissive_thirdbrakelight" or "player_third_brakelight" => "thirdbrake",
        "colored_glass" when glass.TryGetValue(index, out var g) && g.Mode is 1 or 2 => glass[index].Mode == 1 ? "glassHeadlight" : "glassBrakelight",
        "chrome" when CarDefinition.ChromeIsHeadlight(data, index) => "chromeHeadlight",
        "emissive_coplight_pass1" => CarDefinition.CoplightSide(data, template, index) switch { 1 => "coplightLeft", 0 => "coplightRight", _ => "coplight" },
        "emissive_coplight_pass2" => "coplight",
        _ => null,
    };

    /// <summary>GU-172: the `basecolor` an emissive light class's setup writes (R, G, B, template alpha), from its
    /// registry switches (`headlights_on`; `tlights_on` + `blights_on`; `reverselight_lights_on`) as the pack holds them
    /// (all off), or null for other templates. The engine replaces it with the car's levels (<see cref="Model.Lights"/>).</summary>
    static (int R, int G, int B, int A)? EmissiveBasecolor(byte[] data, string template)
    {
        float On(string name) => CarDefinition.ReadRegistryValue(data, name) ?? 0f;
        switch (template)
        {
            case "emissive_headlight":
                return On("headlights_on") == 0f ? (255, 255, 255, 0) : null;
            case "emissive_brakelight" or "player_brakelight":
            {
                float f = On("tlights_on") * 0.5f + On("blights_on") * 0.5f;
                int g = (int)((f * 0.5f + 0.5f) * 255f) & 0xFF;
                return (g, g, g, 255);
            }
            case "emissive_thirdbrakelight" or "player_third_brakelight":
            {
                // FUN_003C1E28: f = `thirdbrake_on` · 0.5, grey (int)((f · 0.5 + 0.5) · 255), alpha 0x80.
                int g = (int)((On("thirdbrake_on") * 0.5f * 0.5f + 0.5f) * 255f) & 0xFF;
                return (g, g, g, 255);
            }
            // FUN_003C2AF0 / FUN_003C2ED8: grey (int)((v · 0.5 + 0.5) · 255), v the cop light level, 0 in the pack.
            case "emissive_coplight_pass1" or "emissive_coplight_pass2":
                return (127, 127, 127, 255);
            case "emissive_reverselight" or "player_reverselight":
            {
                int g = (int)((On("reverselight_lights_on") * 0.5f + 0.5f) * 255f) & 0xFF;
                return (g, g, g, 255);
            }
            default:
                return null;
        }
    }

    /// <summary>The first pass of `shaderlib/<template>.shadert` (its PS2 section, up to the first `nextpass`): its
    /// `ps2microcode` program, `texcombine` (default modulate) and `basecolor` (default 255 255 255 255).</summary>
    /// <remarks>A pass without a registered program (none named, or `builtin`, which the registry FUN_002AEA70 does
    /// not hold, so the pass keeps microcode index 0) runs the base renderer the draw selected: the car and pedestrian
    /// draws call FUN_002A4DE0(0, 0), VU program 1. With `lighting dir` (state 1 = 1, sent as mem 34.x bit value 2),
    /// `texgen passthru` and `texsrc 0` (layer byte +0x11 = 0) its batch entry takes the lit branch 0x25C (vu1.md
    /// "Program 1"): the program is reported as <see cref="BuiltinDir"/>.</remarks>
    private (string? Program, string TexCombine, int R, int G, int B, int A) TemplateFirstPass(string template)
    {
        string name = template.EndsWith(".shadert", StringComparison.OrdinalIgnoreCase) ? template : template + ".shadert";
        if (_templatePasses.TryGetValue(name, out var pass)) return pass;
        pass = (null, "modulate", 255, 255, 255, 255);
        if (Exists("shaderlib/" + name))
        {
            bool ps2 = false;
            string? lighting = null, texgen = null, texsrc = null, colorwrite = null;
            foreach (var raw in System.Text.Encoding.Latin1.GetString(ReadFile("shaderlib/" + name)).Split((char)10))
            {
                var line = raw.Trim();
                var w = line.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
                if (line.StartsWith("#if PS2", StringComparison.Ordinal)) ps2 = true;
                else if (line.StartsWith("#else", StringComparison.Ordinal) || line.StartsWith("#endif", StringComparison.Ordinal)) ps2 = false;
                else if (!ps2 || w.Length == 0 || line.StartsWith(';')) continue;
                else if (w[0] == "nextpass") break;
                else if (w[0] == "ps2microcode" && w.Length > 1 && pass.Program is null) pass.Program = w[1];
                else if (w[0] == "lighting" && w.Length > 1) lighting = w[1];
                else if (w[0] == "texgen" && w.Length > 1) texgen = w[1];
                else if (w[0] == "texsrc" && w.Length > 1) texsrc = w[1];
                else if (w[0] == "colorwrite" && w.Length > 1) colorwrite = w[1];
                else if (w[0] == "texcombine" && w.Length > 1) pass.TexCombine = w[1];
                else if (w[0] == "basecolor" && w.Length > 4 && int.TryParse(w[1], out int r) && int.TryParse(w[2], out int g)
                         && int.TryParse(w[3], out int b) && int.TryParse(w[4], out int a))
                    (pass.R, pass.G, pass.B, pass.A) = (r, g, b, a);
            }
            // A first pass that writes only the frame alpha (`colorwrite a`: `sprocket`, whose pass 2 lays the map by it)
            // shows no colour of its own (LoadCar draws `sprocket` as masked chrome, R-13).
            if (pass.Program is null or "builtin" && lighting == "dir" && texgen is null or "passthru" && texsrc is null or "0" && colorwrite != "a")
                pass.Program = BuiltinDir;
            else if (pass.Program == "builtin") pass.Program = null;
        }
        return _templatePasses[name] = pass;
    }

    /// <summary>The state ids that decide how a texel is written (cull, blend, alphafunc, alpharef, depthwrite,
    /// colorwrite, alphablend, failalpha; models.md "Material render states").</summary>
    private static readonly HashSet<int> StateIds = [0, 3, 4, 5, 7, 9, 11, 12];

    /// <summary>Single-pass templates only: a multi-pass template keeps the default pass (GU-125).</summary>
    private static IReadOnlyDictionary<int, int>? StatesOrNull(TemplateStates? s) => s is { MultiPass: false, States.Count: > 0 } ? s.States : null;

    /// <summary>The parsed PS2 section of `shaderlib/<template>` (cached), or null when the template is missing.</summary>
    private TemplateStates? TemplateStatesOf(string template)
    {
        if (!template.EndsWith(".shadert", StringComparison.OrdinalIgnoreCase)) template += ".shadert";
        if (!_templateStates.TryGetValue(template, out var states))
        {
            string path = "shaderlib/" + template;
            states = _templateStates[template] = Exists(path) ? TemplateStates.Parse(System.Text.Encoding.Latin1.GetString(ReadFile(path))) : null;
        }
        return states;
    }

    /// <summary>True when `shaderlib/<template>`'s single pass writes Cs whatever the source alpha.</summary>
    private bool TemplateOpaqueAnyAlpha(string template)
    {
        if (!template.EndsWith(".shadert", StringComparison.OrdinalIgnoreCase)) template += ".shadert";
        if (!_templateStates.TryGetValue(template, out var states))
        {
            string path = "shaderlib/" + template;
            states = _templateStates[template] = Exists(path) ? TemplateStates.Parse(System.Text.Encoding.Latin1.GetString(ReadFile(path))) : null;
        }
        return states?.IsOpaque(false) ?? false;
    }

    /// <summary>True when `shaderlib/<template>` draws this material opaquely (see <see cref="TemplateStates.IsOpaque"/>).</summary>
    private bool TemplateOpaque(string template, Mesh mesh, MeshMaterial material)
    {
        if (!_templateStates.TryGetValue(template, out var states))
        {
            string path = "shaderlib/" + template;
            states = _templateStates[template] = Exists(path) ? TemplateStates.Parse(System.Text.Encoding.Latin1.GetString(ReadFile(path))) : null;
        }
        if (states is null) return false;
        bool alphaZero = material.Triangles.Length > 0 && material.Triangles.All(i => i < mesh.Vertices.Count && mesh.Vertices[i].Colour.W <= 1 / 128f);
        return states.IsOpaque(alphaZero);
    }

    /// <summary>
    /// Assembles a stock car: the LOD 0 meshes embedded in the car definition (vp_x.pck) plus every stock part
    /// (names containing "_stk_" or "stock"). Parts are modelled in car space, so no transforms are needed.
    /// Untextured: car textures are in the pf05 packs under resources/vehicle (not yet decoded).
    /// </summary>
    /// <summary>A `model/*.mod` text mesh (mod.md): one part, textures resolved by name.</summary>
    public Model LoadMod(string path)
    {
        var mod = AgeMod.Parse(System.Text.Encoding.Latin1.GetString(ReadFile(path)));
        var warnings = new List<string>();
        var textures = mod.Materials.Select(m => m.Textures.Count > 0 ? ResolveTexture(DirectoryOf(path), m.Textures[0] + ".tex", warnings) : null).ToList();
        var part = new ModelPart(path, mod.ToMesh(), Matrix4x4.Identity, textures);
        return new Model(path, new TypeFile { Shaders = [], Lods = [] }, "high", [part], warnings);
    }

    /// <summary>
    /// A single-prop pack (`resources/prop/<variant>_<name>.pck`, city.md "props"): the root word at 0x80 points at the
    /// prop type, whose +0xB4 is its compiled mesh (504 of the 630 single-prop packs; the 126 race layout packs list
    /// several types, exported as one part each; a few packs take their mesh from elsewhere). Materials resolve like the city's
    /// (base texture only).
    /// </summary>
    public Model LoadProp(string path)
    {
        var data = ReadFile(path);
        uint baseAddr = BitConverter.ToUInt32(data, 0);
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        var warnings = new List<string>();
        var parts = new List<ModelPart>();
        var headers = PckMesh.FindEmbedded(data).ToHashSet();
        var textures = CityTextures.Find(data).Where(t => t.Level == 0).ToDictionary(t => t.ObjectOffset);
        // Root at 0x80: a single prop type, or (race layout packs) u16 count / capacity at 0x84 and 0x80 → an array
        // of prop-type pointers; their placements are the race's `numBangers` lines (.rac).
        ushort count = BitConverter.ToUInt16(data, 0x84), capacity = BitConverter.ToUInt16(data, 0x86);
        var types = new List<int>();
        if (count > 0 && count == capacity && count < 256)
        {
            int array = Reb(BitConverter.ToUInt32(data, 0x80));
            for (int i = 0; i < count; i++) types.Add(Reb(BitConverter.ToUInt32(data, array + 4 * i)));
        }
        else types.Add(Reb(BitConverter.ToUInt32(data, 0x80)));
        foreach (int type in types)
        {
            if (type < 0x80 || type + 0xBC > data.Length) continue;
            string name = Reb(BitConverter.ToUInt32(data, type + 8)) is int n && n >= 0x80 && n < data.Length
                ? System.Text.Encoding.ASCII.GetString(data, n, Array.IndexOf(data, (byte)0, n) - n) : $"0x{type:x}";
            int mesh = Reb(BitConverter.ToUInt32(data, type + 0xB4));
            if (!headers.Contains(mesh)) { warnings.Add($"{name}: no embedded mesh at type +0xB4."); continue; }
            var m = PckMesh.ReadAt(data, mesh).ToMesh();
            // Materials as in the city (mesh +0x0C → u16 material IDs; type +0xB8 → the material table); the base
            // texture of each (layers not applied); prop textures are resident in the pack.
            var materials = new CityMaterials(data, Reb(BitConverter.ToUInt32(data, type + 0xB8)));
            var ids = materials.MaterialIds(mesh);
            string? TextureFor(int id)
            {
                if (materials.Shader(id) is not { } sh || !textures.TryGetValue(sh.BaseTexture, out var t)) return null;
                string key = $"{path}#tex{sh.BaseTexture:x}";
                if (!_slotTextures.ContainsKey(key))
                {
                    try
                    {
                        _slotTextures[key] = new Texture { Width = t.Tex0.Width, Height = t.Tex0.Height, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = CityTextures.DecodeRgba(data, t) };
                    }
                    catch (Exception ex) when (ex is InvalidDataException or InvalidOperationException or NotSupportedException) { return null; }
                }
                return key;
            }
            var texList = m.Materials.Select((_, k) => k < ids.Count ? TextureFor(ids[k]) : null).ToList();
            parts.Add(new ModelPart($"{name}@0x{mesh:x}", m, Matrix4x4.Identity, texList));
            int missing = texList.Count(x => x is null);
            if (missing > 0) warnings.Add($"{name}: {missing} of {texList.Count} materials untextured.");
        }
        if (parts.Count == 0) warnings.Add("No prop mesh in this pack.");
        return new Model($"{path}:prop", new TypeFile { Shaders = [], Lods = [] }, "high", parts, warnings);
    }

    /// <summary>
    /// A city prop library (`resources/prop/<city>_<time>_<weather>[_garage]_props.pck`, city.md): 29 class lists
    /// of placed instances (count +0x10 + 4k, pointer array +0x84 + 4k from the root at 0x80). Each instance is
    /// { next, prev, flags, prop type +0x0C, … }, and its world matrix comes from the class's vt+0x24:
    /// classes 9 / 10 / 11 / 23 / 24 (0x5C32C0) and 5 / 19 / 20 (0x5C4300) a 4 × 3 matrix inline at +0x30; classes
    /// 1 / 2 / 15 / 16 (FUN_003977C0) the XYZ Euler angles at +0x20 (FUN_00240040) and the position at +0x14; all
    /// draw through FUN_0038EC00 (vt+0x18). Class 0 types are lights without a mesh.
    /// </summary>
    /// <param name="colourTable">The city's colour table: the prop draw (0x38BEE0) uploads the city object's
    /// (DAT_00615B40) table, so prop vertices with a +2 light index use it; null leaves them white.</param>
    public Model LoadPropLibrary(string path, IReadOnlyList<Vector4>? colourTable = null)
    {
        var data = ReadFile(path);
        uint baseAddr = BitConverter.ToUInt32(data, 0);
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        var warnings = new List<string>();
        var parts = new List<ModelPart>();
        var headers = PckMesh.FindEmbedded(data).ToHashSet();
        var meshes = new Dictionary<int, (Mesh Mesh, List<string?> Textures)?>();
        var cards = new HashSet<int>();
        var scroll = new Dictionary<string, Vector2>();
        var billboards = new HashSet<string>();
        var frames = new Dictionary<string, (float, IReadOnlyList<string>)>();
        var tints = new Dictionary<string, Vector4>();
        var layers = new Dictionary<string, LayeredMaterial>();
        var states = new Dictionary<string, IReadOnlyDictionary<int, int>>();
        var libraryMaterials = new CityMaterials(data, Reb(BitConverter.ToUInt32(data, 0x8C)));
        var textures = CityTextures.Find(data, libraryMaterials.TagDelta).Where(t => t.Level == 0).ToDictionary(t => t.ObjectOffset);
        (Mesh, List<string?>)? TypeMesh(int type)
        {
            if (meshes.TryGetValue(type, out var cached)) return cached;
            (Mesh, List<string?>)? result = null;
            int mesh = Reb(BitConverter.ToUInt32(data, type + 0xB4));
            if (headers.Contains(mesh))
            {
                var m = PckMesh.ReadAt(data, mesh).ToMesh(colourTable);
                // The library's material table is shared: root +0x0C (type +0xB8 is 0 in libraries).
                var materials = libraryMaterials;
                var ids = materials.MaterialIds(mesh);
                string? RawTexture(int offset)
                {
                    if (!textures.TryGetValue(offset, out var t)) return null;
                    string key = $"{path}#tex{offset:x}";
                    if (!_slotTextures.ContainsKey(key))
                    {
                        try { _slotTextures[key] = new Texture { Width = t.Tex0.Width, Height = t.Tex0.Height, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = CityTextures.DecodeRgba(data, t) }; }
                        catch (Exception ex) when (ex is InvalidDataException or InvalidOperationException or NotSupportedException) { return null; }
                    }
                    return key;
                }
                string? TextureFor(int id)
                {
                    if (materials.Shader(id) is not { } sh || RawTexture(sh.BaseTexture) is not { } key) return null;
                    if ((sh.Kind is CityShaderKind.GarageLightmap or CityShaderKind.GarageCar) && RawTexture(sh.LayerTexture) is { } light)
                    {
                        string pair = $"{key}@{(sh.Kind == CityShaderKind.GarageCar ? "car" : "light")}{sh.LayerTexture:x}_{id}";
                        _slotTextures[pair] = _slotTextures[key];
                        layers[pair] = new LayeredMaterial(sh.Kind, light, sh.Tint, Vector2.One);
                        return pair;
                    }
                    // GU-183: the class-2 templates 5 hdr_object / 6 doublesided / 7 double_sided_hdr_object replace the prop
                    // begin's states with their own, basecolor included (FUN_002B3B30; city.md "Class-2 templates").
                    if (PropTemplate(sh.Template) is { } name && StatesOrNull(TemplateStatesOf(name)) is { } own)
                    {
                        string templated = FormattableString.Invariant($"{key}@t{sh.Template}");
                        if (sh.Tint != Vector4.One) templated += FormattableString.Invariant($"@tint{sh.Tint.X:R},{sh.Tint.Y:R},{sh.Tint.Z:R},{sh.Tint.W:R}");
                        _slotTextures[templated] = _slotTextures[key];
                        states[templated] = own;
                        if (sh.Tint != Vector4.One) tints[templated] = sh.Tint;
                        return templated;
                    }
                    if (sh.UvScrollProblem is { } problem) warnings.Add($"card material {id}: UV waveform not decoded ({problem})");
                    // Materials are keyed by texture, and cards sharing a texture can scroll at different speeds
                    // (Detroit: 0.1 and 0.15), so a scrolling card gets its own key for the same texture.
                    // Cards also carry their template's `basecolor %3..%6` tint (GU-31), so tinted cards get a key per tint.
                    if (sh.Frames.Count > 1 && sh.Frames.Select(RawTexture).ToList() is var own2 && own2.All(k => k is not null))
                    {
                        string animated = FormattableString.Invariant($"{key}@frames{id}");
                        _slotTextures[animated] = _slotTextures[key];
                        frames[animated] = (sh.FrameRate, own2!);
                        return animated;
                    }
                    if (sh.Kind != CityShaderKind.Card) return key;
                    string keyed = key + "@card";
                    if (sh.UvScroll != Vector2.Zero) keyed += FormattableString.Invariant($"@uv{sh.UvScroll.X:R},{sh.UvScroll.Y:R}");
                    if (sh.Tint != Vector4.One) keyed += FormattableString.Invariant($"@tint{sh.Tint.X:R},{sh.Tint.Y:R},{sh.Tint.Z:R},{sh.Tint.W:R}");
                    _slotTextures[keyed] = _slotTextures[key];
                    billboards.Add(keyed);
                    if (sh.UvScroll != Vector2.Zero) scroll[keyed] = sh.UvScroll;
                    if (sh.Tint != Vector4.One) tints[keyed] = sh.Tint;
                    return keyed;
                }
                // GU-182: the parked car's light factor per vertex, in the second UV set its templates do not read.
                var parked = m.Materials.Where((_, k) => k < ids.Count && materials.Shader(ids[k])?.Kind == CityShaderKind.GarageCar).SelectMany(x => x.Triangles).ToHashSet();
                if (parked.Count > 0)
                    m = new Mesh
                    {
                        Vertices = m.Vertices.Select((v, i) => parked.Contains(i) ? v with { Uv2 = new Vector2(CityMaterials.ParkedCarLight(v.Normal), 0) } : v).ToList(),
                        Materials = m.Materials,
                    };
                result = (m, m.Materials.Select((_, k) => k < ids.Count ? TextureFor(ids[k]) : null).ToList());
                // Flare cards (shader class 0x13, city_flarebg / city_flarelightmap: blend normal, alphafunc less 0 with
                // failalpha rgbaonly, so colour without depth) draw in their own pass.
                if (ids.Count > 0 && ids.All(id => materials.Shader(id)?.Kind == CityShaderKind.Card)) cards.Add(type);
            }
            meshes[type] = result;
            return result;
        }
        // A flare card's prop type draws in the pass its lod flags pick (FUN_00396DA8): `alpha` 0x40, `reflect` 4 /
        // `ground` 2 (CardReflect), none 0x20 (Card).
        // The prop type's lod flags (FUN_00395410): `alpha` +0x94 → pass 0x40, `reflect` +0x95 → 4 (phase 4, the
        // reflection target), `ground` +0x96 → 2 (the opaque phase), none → pass 0x20, which starts from the
        // render-state defaults (GU-29). No shipped type sets more than one.
        static CityPass PropPass(byte[] data, int type) =>
            data[type + 0x94] != 0 ? CityPass.Prop : data[type + 0x95] != 0 ? CityPass.PropReflect : data[type + 0x96] != 0 ? CityPass.PropGround : CityPass.PropDefault;
        static CityPass CardPass(byte[] data, int type) =>
            data[type + 0x94] != 0 ? CityPass.CardAlpha : data[type + 0x95] != 0 || data[type + 0x96] != 0 ? CityPass.CardReflect : CityPass.Card;
        int placed = 0, skipped = 0;
        for (int k = 0; k < 29; k++)
        {
            int count = BitConverter.ToInt32(data, 0x80 + 0x10 + 4 * k);
            if (count <= 0) continue;
            if (k is not (1 or 2 or 5 or 9 or 10 or 11 or 15 or 16 or 19 or 20 or 23 or 24)) { if (k != 0) warnings.Add($"class {k}: {count} instances not decoded"); skipped += count; continue; }
            int array = Reb(BitConverter.ToUInt32(data, 0x80 + 0x84 + 4 * k));
            for (int i = 0; i < count; i++)
            {
                int e = Reb(BitConverter.ToUInt32(data, array + 4 * i));
                int type = Reb(BitConverter.ToUInt32(data, e + 0x0C));
                if (type < 0x80 || type + 0xBC > data.Length || TypeMesh(type) is not { } tm) { skipped++; continue; }
                var world = MC3DE.Formats.Physics.PropPhysics.InstanceWorld(data, e, k)!.Value;
                int mesh = Reb(BitConverter.ToUInt32(data, type + 0xB4));
                var pass = cards.Contains(type) ? CardPass(data, type) : PropPass(data, type);
                parts.Add(new ModelPart($"{path}#prop{k}.{i}@0x{mesh:x}", tm.Item1, world, tm.Item2, pass));
                placed++;
                // Break parts (city.md "Break parts"): instance +0x2E count, +0x14 entries (+0x00 the part's prop
                // type), each at the parent's matrix moved by the type's *(+0x58)[j] +0x04 offset; drawn by the engine
                // only once the parent breaks.
                if (k is 9 or 10 or 11 or 23 or 24 && (int)data[e + 0x2E] is > 0 and int n)
                {
                    int list = Reb(BitConverter.ToUInt32(data, e + 0x14)), offsets = Reb(BitConverter.ToUInt32(data, type + 0x58));
                    for (int j = 0; j < n; j++)
                    {
                        int pt = Reb(BitConverter.ToUInt32(data, list + 0x10 * j));
                        if (pt < 0x80 || pt + 0xBC > data.Length || TypeMesh(pt) is not { } ptm) continue;
                        int o = Reb(BitConverter.ToUInt32(data, offsets + 4 * j));
                        var offset = o >= 0x80 && o + 0x10 <= data.Length ? new Vector3(BitConverter.ToSingle(data, o + 4), BitConverter.ToSingle(data, o + 8), BitConverter.ToSingle(data, o + 12)) : Vector3.Zero;
                        int pmesh = Reb(BitConverter.ToUInt32(data, pt + 0xB4));
                        var ppass = cards.Contains(pt) ? CardPass(data, pt) : PropPass(data, pt);
                        parts.Add(new ModelPart($"{path}#prop{k}.{i}~{j}@0x{pmesh:x}", ptm.Item1, Matrix4x4.CreateTranslation(offset) * world, ptm.Item2, ppass));
                    }
                }
            }
        }
        warnings.Add($"{placed} props placed, {skipped} skipped (lights without meshes or undecoded classes).");
        return new Model($"{path}:props", new TypeFile { Shaders = [], Lods = [] }, "high", parts, warnings)
        {
            UvScroll = scroll,
            Billboards = billboards,
            TextureFrames = frames,
            Tints = tints,
            Layers = layers,
            MaterialStates = states,
        };
    }

    /// <summary>GU-183: the template file of a class-2 prop material whose states differ from the prop begin's, or null.
    /// Template 8 `doublesided_prop` sets only `cull none`, which the props have already.</summary>
    private static string? PropTemplate(int template) => template switch
    {
        5 => "city/hdr_object",
        6 => "city/doublesided",
        7 => "city/double_sided_hdr_object",
        _ => null,
    };

    /// <summary>The base renderer's lit pass (VU program 1, branch 0x25C; <see cref="TemplateFirstPass"/>).</summary>
    public const string BuiltinDir = "builtin:dir";

    /// <summary>The named VU programs 6–17 that colour with the object rig × mem 42 (vu1.md; R-13), and program 1's lit
    /// branch, which also takes the vertex colour (<see cref="BuiltinDir"/>).</summary>
    private static readonly HashSet<string> RigPrograms = ["cpv_distort_vtx_dc", "noise_cn_lighttexgen_dc", "noise_cn_pointlight_dc",
        "noise_pointlight_dc", "specular2_dc", "carbon_fiber_dc", "distort_dc", "skinned_fresnel", "texgen_fresnel_dc", "light_texgen_dc", BuiltinDir];

    public Model LoadCar(string packagePath, bool rimsOnly = false, bool tipsOnly = false, bool headsOnly = false)
    {
        var pkg = Package(packagePath);
        string carName = Path.GetFileNameWithoutExtension(packagePath);
        var definition = pkg.Entries.First(e => e.Name.EndsWith($"/{carName}.pck", StringComparison.OrdinalIgnoreCase));
        var data = pkg.Read(definition);
        var warnings = new List<string>();
        var parts = new List<ModelPart>();

        var lods = CarDefinition.FindLodDescriptors(data);
        var shaders = CarDefinition.ReadShaders(data);
        var shaderTextures = CarDefinition.ReadShaderTableFull(data);
        var shaderBindings = CarDefinition.ReadShaderBindings(data);
        var slotKeys = new Dictionary<string, IReadOnlyList<string>>();
        var texgenKeys = new Dictionary<string, Vector4>();
        var paintFresnelKeys = new HashSet<string>();
        var rubberKeys = new Dictionary<string, bool>();
        var tyreKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var emissiveKeys = new HashSet<string>();
        var lightKeys = new Dictionary<string, string>();
        var glassMapKeys = new HashSet<string>();
        var windowKeys = new Dictionary<string, Vector4>();
        var carbonKeys = new Dictionary<string, Vector2>();
        var maskedKeys = new Dictionary<string, Vector4>();
        var maskedSpecular = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var maskedLit = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var rimOverlayKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var shinyKeys = new Dictionary<string, (bool, bool)>(StringComparer.OrdinalIgnoreCase);
        var shinyTextureKeys = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        var headMorphKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var brakeKeys = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        var packTextures = CarDefinition.ReadPackTextures(data);
        var glass = CarDefinition.ReadGlassColours(data);
        var windowTint = CarDefinition.ReadWindowTint(data);
        var states = CarDefinition.ReadShaderStates(data);
        var buckets = CarDefinition.ReadShaderBuckets(data);
        var keyBuckets = new Dictionary<string, HashSet<int>>(StringComparer.OrdinalIgnoreCase);
        // A shader's named texture: the texture library's (the shared car textures such as taillights, grilles, fog
        // lights, carbon fibre: plain .tex files on the disc), else the car pack's own (`vp_<car>_trim`; FUN_002B6DC0),
        // else the template's preview colour: bindings naming `none`, only runtime slots, or the pack's flat white
        // 8 × 8 masks `window` / `noalpha` outside `colored_glass` (whose instance colour tints the mask; GU-12).
        // Material key → the first passes of the templates that use it (RigLit).
        var keyPasses = new Dictionary<string, HashSet<(string? Program, string TexCombine, int R, int G, int B, int A)>>(StringComparer.OrdinalIgnoreCase);
        var keyTemplates = new Dictionary<string, HashSet<string>>(StringComparer.OrdinalIgnoreCase);
        var keyStates = new Dictionary<string, HashSet<string?>>(StringComparer.OrdinalIgnoreCase);
        string? Note(string? key, MeshMaterial mat)
        {
            if (key is null) return null;
            string template = mat.ShaderIndex < shaders.Count ? shaders[mat.ShaderIndex].Template : "unknown";
            if (!keyPasses.TryGetValue(key, out var set)) keyPasses[key] = set = [];
            if (!keyTemplates.TryGetValue(key, out var ts)) keyTemplates[key] = ts = [];
            ts.Add(template);
            // The instance's first-pass texel-write states, when its template has one pass (carpaint's maths: R-11).
            // masked_chrome's two passes (R-11): pass 1 (`colorwrite a`) writes texture %0's alpha, pass 2 (`texture %1`:
            // `__envmap__` in every pack, `texcombine modulate`, `ps2blend Cs Cd Ad Cd`, `alphafunc always`, `colorwrite
            // rgba`) draws the lit map × the class's basecolor over the frame by that alpha. The engine draws both as one
            // fragment of colour pass 2's and alpha Ad, normal-blended over an always-passing test with z written.
            var masked = template == "masked_chrome" && CarDefinition.SecondLayerTextures(data, mat.ShaderIndex) is ["__envmap__", ..]
                && CarDefinition.ChromeSetup(data, template, mat.ShaderIndex) is { } ms ? ms : ((Vector4, (int, int, int, int))?)null;
            // `sprocket` (the bikes; class vtable 0x62ED38, draw FUN_003BA780, R-13) is masked_chrome's shape: pass 1 (the
            // base renderer, `colorwrite a`, `decal`, basecolor 0x80FFFFFF) writes texture %0's alpha × the vertex alpha
            // byte / 255; pass 2 (program 6's texgen, `lighting dir`, `texture %1` = `__envmap__` in every pack,
            // `modulate2x`, `ps2blend Cs Cd Ad Cd`) lays the map × the rig lifted by the constant 0.2 (FUN_002AE1D0) ×
            // 255 / 128 by it, at 0.5 · (0.8 · clip.xy + n_c.xy) + 0.5 (mem 53 = (0.8, 1, 1, 1), FUN_003B5FF0).
            bool sprocket = template == "sprocket" && CarDefinition.SecondLayerTextures(data, mat.ShaderIndex) is ["__envmap__", ..];
            if (sprocket) masked = (new Vector4(0.8f, 0.5f, 0.5f, 0.2f), (255, 255, 255, 255));
            // GU-172: `default_shiny` is class 0x62F3C0, the rims' `default_shiny_rim` (the template factory FUN_003B3800 at 0x3B3E3C; draw
            // FUN_003BB378, mem 53 = DAT_00618960 = (0.8, 0.2, 0.8, 1)); its pass 2 (program 7, `texture %1` = the second
            // layer's map, basecolor 64 64 64 127 under `modulate`, `ps2blend Cs 0 Ad Cd`) is `default_shiny_rim`'s:
            // the map × 32 / 128 added by pass 1's frame alpha (program 7's texgen is program 11's word for word).
            if (template == "default_shiny" && CarDefinition.SecondLayerTextures(data, mat.ShaderIndex) is [var dmap, ..] && dmap is "__envmap__" or "__specular__")
                shinyKeys[key] = (false, dmap == "__specular__");
            // `emissive_thirdbrakelight` (class 0x62E7B0, 0x3B3A58; draw FUN_003C2060, setup FUN_003C1E28: mem 53 =
            // DAT_00618960 = (0.8, 0.2, 0.8, 1)): pass 2 (program 7, `lighting none`, the second layer's `__envmap__`,
            // `modulate`, its own basecolor 255, `blendset normal`) is `default_shiny_rim_no_alpha`'s pass (GU-172).
            if (template == "emissive_thirdbrakelight" && CarDefinition.SecondLayerTextures(data, mat.ShaderIndex) is ["__envmap__", ..])
                shinyKeys[key] = (true, false);
            // The cop light lenses (GU-172): `_pass1` (class 0x62E700, FUN_003C2AF0) uploads mem 53 = DAT_00618970, `colored_glass`'s,
            // and `_pass2` (0x62E6A8, FUN_003C2ED8) DAT_00618960, the third brake light's; both second passes are
            // `modulate`, `blendset normal`, basecolor 255 over `__envmap__`.
            if (template is "emissive_coplight_pass1" or "emissive_coplight_pass2" && CarDefinition.SecondLayerTextures(data, mat.ShaderIndex) is ["__envmap__", ..])
            {
                if (template == "emissive_coplight_pass1") glassMapKeys.Add(key);
                else shinyKeys[key] = (true, false);
            }
            // `rubber` (the factory at 0x3B3F30, vtable 0x62F520): its pass 2 over the map (Model.Rubber).
            if (template == "rubber" && CarDefinition.SecondLayerTextures(data, mat.ShaderIndex) is [var rmap, ..] && rmap is "__envmap__" or "__specular__")
                rubberKeys[key] = rmap == "__specular__";
            if (!keyStates.TryGetValue(key, out var ks)) keyStates[key] = ks = [];
            // GU-127: `default_shiny` (two passes) keeps its first pass's own list as the rims' `default_shiny_rim` does: pass
            // 1 is GEQUAL alpharef 32 with `failalpha rgbaonly` (the x_off save's Jetta trim: TEST 0x5110B, ALPHA 0x44), and
            // pass 2 (`ps2blend Cs 0 Ad Cd`) adds the map by that frame alpha, which the engine folds premultiplied on
            // the GEQUAL pipelines (`Pass::TypeBlendGequal`) so both passes are summed before the one clamp.
            bool shinyAdd = template == "default_shiny" && shinyKeys.TryGetValue(key, out var sk) && !sk.Item1;
            // GU-172: the two-pass templates the engine folds into one fragment draw under their first pass's list as well.
            // `colored_glass` pass 1 sets no alphafunc, so it keeps the car's ALWAYS (the garage save's Scion: TEST 0x51103
            // for its alpha-50 lens); the model's default pass (GREATER 55 / 128) dropped the lens wherever the map added
            // too little alpha.
            bool folded = template is "colored_glass" or "rubber" or "emissive_thirdbrakelight" or "emissive_coplight_pass1" or "emissive_coplight_pass2";
            if (masked is not null) ks.Add("3=0,4=1,9=15");
            else ks.Add(template != "carpaint" && (shinyAdd || folded || TemplateStatesOf(template) is { MultiPass: false }) && states.TryGetValue(mat.ShaderIndex, out var ps)
                ? string.Join(",", ps.Where(e => StateIds.Contains(e.Key)).OrderBy(e => e.Key).Select(e => $"{e.Key}={e.Value}"))
                : null);
            // The draw sweep that draws it (instance +4 bits 7..11, FUN_002A98C8); -1 when the table has no object.
            if (!keyBuckets.TryGetValue(key, out var kb)) keyBuckets[key] = kb = [];
            kb.Add(buckets.TryGetValue(mat.ShaderIndex, out int bucket) ? bucket : -1);
            var first = TemplateFirstPass(template);
            // The instance's own `basecolor` (state 8, its template arguments substituted: black_matte's `tint`).
            if (states.TryGetValue(mat.ShaderIndex, out var st) && st.TryGetValue(8, out uint bc))
                (first.R, first.G, first.B, first.A) = ((int)(bc & 0xFF), (int)(bc >> 8 & 0xFF), (int)(bc >> 16 & 0xFF), (int)(bc >> 24) * 2);
            // colored_glass draws with its instance colour as `basecolor` (CarDefinition.ReadGlassColours).
            if (key.Contains("@colored_glass#", StringComparison.Ordinal) && glass.TryGetValue(mat.ShaderIndex, out var gc)) (first.R, first.G, first.B, first.A) = (gc.R, gc.G, gc.B, gc.A);
            if (template == "colored_glass" && CarDefinition.SecondLayerTextures(data, mat.ShaderIndex) is ["__envmap__", ..]) glassMapKeys.Add(key);
            // GU-172: the emissive light classes write `basecolor` in their setups from their `*_on` registry switches,
            // which the car update writes each frame by index (Model.Lights); the pack holds them off, exported here:
            // the headlight (FUN_003C2200) lerps white towards a light colour by `headlights_on` with alpha × it, so off
            // it is white with alpha (0 + 1) >> 1 = 0; the brake light (FUN_003C15F0) and reverse light (FUN_003C0FA0)
            // grey (int)((f · 0.5 + 0.5) · 255) = 127 with alpha 0x80; the taillight (FUN_003C0980) 0x80FFFFFF.
            if (EmissiveBasecolor(data, template) is { } eb) (first.R, first.G, first.B, first.A) = eb;
            if (LightOf(data, template, mat.ShaderIndex, glass) is { } light) lightKeys[key] = light;
            if (template is "emissive_headlight" or "emissive_brakelight" or "emissive_taillight" or "emissive_reverselight" or "player_taillight" or "player_brakelight" or "player_reverselight"
                && shaderBindings is not null && mat.ShaderIndex < shaderBindings.Count && shaderBindings[mat.ShaderIndex].Bindings is [_, "__envmap__", ..])
                emissiveKeys.Add(key);
            // car_window draws with the registry's window tint as `basecolor` (CarDefinition.ReadWindowTint).
            if (key == "none@car_window") (first.R, first.G, first.B, first.A) = windowTint;
            // Its second pass: texture 1 (`__envmap__` in every pack) through program 10's texgen (R-11).
            if (key == "none@car_window" && shaderBindings is not null && mat.ShaderIndex < shaderBindings.Count
                && shaderBindings[mat.ShaderIndex].Bindings is { Count: 2 } wb && wb[1] == "__envmap__")
                windowKeys[key] = CarDefinition.ReadWindowFresnel(data);
            // Carbon fibre's three passes (`fx_carbon_fiber`, `__specular__`, `__envmap__` in every pack; R-11).
            if (template == "carbon_fiber" && shaderBindings is not null && mat.ShaderIndex < shaderBindings.Count
                && shaderBindings[mat.ShaderIndex].Bindings is ["fx_carbon_fiber", "__specular__", "__envmap__", ..]
                && CarDefinition.CarbonUvScale(data, mat.ShaderIndex) is { } carbonUv)
                carbonKeys[key] = carbonUv;
            // aa_trim draws with the registry's trim tint as `basecolor` (CarDefinition.ReadTrimTint).
            if (template == "aa_trim") (first.R, first.G, first.B, first.A) = CarDefinition.ReadTrimTint(data);
            // The chrome classes draw with their registry or own colour as `basecolor` (CarDefinition.ChromeSetup).
            if (key.StartsWith("colour:", StringComparison.Ordinal) && CarDefinition.ChromeSetup(data, template, mat.ShaderIndex) is { } chromeSetup
                && slotKeys.TryGetValue(key, out var chromeSlots) && chromeSlots[0] is "__envmap__" or "__specular__")
                (first.R, first.G, first.B, first.A) = chromeSetup.Color;
            if (masked is { } mc)
            {
                maskedKeys[key] = mc.Item1;
                (first.TexCombine, first.R, first.G, first.B, first.A) = ("modulate", mc.Item2.Item1, mc.Item2.Item2, mc.Item2.Item3, mc.Item2.Item4);
                if (sprocket)
                {
                    (first.Program, first.TexCombine) = ("noise_cn_lighttexgen_dc", "modulate2x");
                    maskedLit.Add(key);
                }
            }
            set.Add(first);
            return key;
        }
        List<string?> Colours(Mesh m) => m.Materials.Select(mat => Note(ColourKey(mat), mat)).ToList();
        string? ColourKey(MeshMaterial mat)
        {
            string template = mat.ShaderIndex < shaders.Count ? shaders[mat.ShaderIndex].Template : "unknown";
            // A texture bound by several templates (the trim atlas: rubber, lit_textured, the emissive lights) gets a
            // key per template, so each keeps its own first pass (RigLit); the exporter writes the image once.
            string? PerTemplate(string key, Func<Texture?> load)
            {
                // Glass instances differ by their own colour: one key per shader.
                string keyed = glass.ContainsKey(mat.ShaderIndex) ? $"{key}@{template}#{mat.ShaderIndex}" : $"{key}@{template}";
                // Carbon fibre instances differ by their UV scale (mem 52, R-11): one key per scale other than 1.
                if (template == "carbon_fiber" && CarDefinition.CarbonUvScale(data, mat.ShaderIndex) is { X: not 1f } cs)
                    keyed += $"~uv{cs.X.ToString(System.Globalization.CultureInfo.InvariantCulture)}";
                // The cop light lenses flash by side.
                if (CarDefinition.CoplightSide(data, template, mat.ShaderIndex) is { } side) keyed += $"~side{side}";
                // masked_chrome instances with their own arguments (colour, lift) differ from the registry's (R-11).
                if (template == "masked_chrome" && CarDefinition.ChromeSetup(data, template, mat.ShaderIndex) is { } mi
                    && CarDefinition.ChromeSetup(data, template, -1) is { } mr && mi != mr)
                    keyed += $"~{mi.Color.R},{mi.Color.G},{mi.Color.B},{mi.Texgen.W.ToString(System.Globalization.CultureInfo.InvariantCulture)}";
                if (!_slotTextures.ContainsKey(keyed))
                {
                    if (!_slotTextures.TryGetValue(key, out var tex) && load() is { } loaded) _slotTextures[key] = tex = loaded;
                    if (tex is null) return null;
                    _slotTextures[keyed] = tex;
                }
                return keyed;
            }
            // The chrome classes draw only texture %0 (their templates' single pass): an instance whose %0 is the
            // environment map or its copy samples that, whatever else its list names (R-11).
            bool envChrome = template is "chrome" or "aa_chrome" or "exhaust_chrome" && shaderBindings is not null && mat.ShaderIndex < shaderBindings.Count
                && shaderBindings[mat.ShaderIndex].Bindings is { Count: > 0 } envNames && envNames[0] is "__envmap__" or "__specular__";
            if (!envChrome && shaderTextures is not null && mat.ShaderIndex < shaderTextures.Count && shaderTextures[mat.ShaderIndex].Texture is { } texName
                && ResolveTexture("vehicle/shared_texture/", texName + ".tex") is { } texPath
                && PerTemplate(texPath, () => LoadTexture(texPath)) is { } sharedKey)
                return sharedKey;
            // `none`: the library's texture of that name, built by FUN_002B7038 as an 8 × 8 PSMT4 image whose 16
            // palette entries are (255, 255, 255, 0x80): opaque white. Bound for the rig-lit templates only (the named
            // programs and the base renderer's lit branch, R-13), so the colour is the rig × the pass's basecolor.
            if (!envChrome && shaderTextures is not null && mat.ShaderIndex < shaderTextures.Count && shaderTextures[mat.ShaderIndex].Texture is "none"
                && RigPrograms.Contains(TemplateFirstPass(template).Program ?? ""))
                return PerTemplate("none", () => new Texture { Width = 1, Height = 1, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = [255, 255, 255, 255] });
            if (!envChrome && shaderTextures is not null && mat.ShaderIndex < shaderTextures.Count && shaderTextures[mat.ShaderIndex].Texture is { } own
                && (own is not ("window" or "noalpha") || glass.ContainsKey(mat.ShaderIndex)) && packTextures.TryGetValue(own, out var pt))
                return PerTemplate($"{definition.Name}#{own}", () => new Texture { Width = pt.Tex0.Width, Height = pt.Tex0.Height, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = CityTextures.DecodeRgba(data, pt) });
            var c = CarDefinition.PreviewColour(template);
            string key = $"colour:{template}";
            // Only runtime slots bound (not carpaint, whose passes the engine draws): one key per slot list.
            if (template != "carpaint" && shaderBindings is not null && mat.ShaderIndex < shaderBindings.Count
                && shaderBindings[mat.ShaderIndex].Bindings is { Count: > 0 } slotNames && (envChrome || slotNames.All(n => n.StartsWith("__", StringComparison.Ordinal))))
            {
                key = $"colour:{template}#{string.Join('+', slotNames)}";
                // The chrome classes (`__envmap__` / `__specular__` through program 6's texgen, R-11): one key per
                // instance setup that differs from the registry's (an instance's own arguments).
                var chrome = slotNames[0] is "__envmap__" or "__specular__" ? CarDefinition.ChromeSetup(data, template, mat.ShaderIndex) : null;
                if (chrome is { } inst && CarDefinition.ChromeSetup(data, template, -1) is { } reg && inst != reg)
                    key += $"~{inst.Color.R},{inst.Color.G},{inst.Color.B},{inst.Texgen.W.ToString(System.Globalization.CultureInfo.InvariantCulture)}";
                if (template == "chrome" && CarDefinition.ChromeIsHeadlight(data, mat.ShaderIndex)) key += "~headlight";
                slotKeys[key] = slotNames;
                if (slotNames[0] == "__metalflake__" && CarDefinition.MetalflakeTexgen(data, template) is { } tg) texgenKeys[key] = tg;
                if (template == "carpaint_novinyl" && CarDefinition.SecondLayerTextures(data, mat.ShaderIndex) is ["__envmap__", ..]) paintFresnelKeys.Add(key);
                if (chrome is { } ct) texgenKeys[key] = ct.Texgen;
            }
            if (!_slotTextures.ContainsKey(key))
                _slotTextures[key] = new Texture
                {
                    Width = 1, Height = 1, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [],
                    Rgba = [(byte)(c.X * 255), (byte)(c.Y * 255), (byte)(c.Z * 255), (byte)(c.W * 255)],
                };
            return (string?)key;
        }
        // The wheel rim (R-13): the rim.ppf slot's LOD-0 mesh, each material keyed by its shader instance in the slot's
        // own shader table (tag delta +0x1308; ReadShaderBindings on the rebased slot). The chrome classes (vu1.md
        // "`light_texgen_dc`"): `more_chrome_wheel_hi_lod` / `_aa` (classes 0x19 / 0x1A, one pass of VU program 17 with
        // texture %0 = `__envmap__` or `__specular__`) and `more_chrome_wheel` (0x18: pass 1 writes %0's alpha, pass 2 lays
        // its second layer, `__envmap__` or `__specular__`, through program 17 by it, as masked_chrome) draw the map at 0.5 · (0.8 · clip.xy + n.xy) + 0.5 ×
        // the rig lifted by `rim_chrome_color_a` × `rim_chrome_color` (FUN_003BDC50 / FUN_003BE4D0); the class defaults
        // (1, 1, 1, 0.2) go out and the engine puts the car's `RimChromecolor` in (Model.RimChrome). The other templates
        // keep the base path with their own %0 texture by name (the slot's first texture when none matches).
        var rimKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        // GU-127: rim chrome keys whose instance sets its own colour (CarDefinition.RimOwnColour), which the class draw
        // uses instead of the car's `RimChromecolor`; each such key carries its colour (`~own(...)`).
        var rimOwnKeys = new Dictionary<string, Vector4>(StringComparer.OrdinalIgnoreCase);
        var rimInsertKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        // GU-112: `look` 0 is the level-0 rim (slow and near); 1..3 the level-1 rim with the spin-blur textures `_m` /
        // `_m_b1` / `_m_b2` (FUN_00304278's level, FUN_003BD4E8's pick; vu1.md "Rim level and spin blur").
        // The brake model of BrakeMdlIdx (the n-th used slot of `brake.ppf`) with its shader classes (GU-169; car-definition.md
        // "Brake discs and calipers"): every mesh of the slot (a car's caliper and its disc), one look per blur texture.
        ModelPart? BrakePart(int model, int look = 0)
        {
            if (LoadBrake(model) is not { } found) return null;
            var (slot, part) = found;
            var pack = Ppf(BrakePath);
            var merged = MergeMeshes(pack.Meshes(slot).Select(m => m.Mesh.ToMesh()).ToList());
            var own = pack.Textures(slot).Where(t => t.Name is not null).GroupBy(t => t.Name!, StringComparer.OrdinalIgnoreCase)
                .ToDictionary(g => g.Key, g => g.First(), StringComparer.OrdinalIgnoreCase);
            if (RebasedSlot(pack, slot) is not { } sdata || CarDefinition.ReadShaderBindings(sdata) is not { } binds) return part;
            string? Image(string name)
            {
                if (!own.TryGetValue(name, out var tex)) return null;
                string key = $"{BrakePath}#{slot}@{tex.ObjectOffset:x}";
                if (!_slotTextures.ContainsKey(key))
                    _slotTextures[key] = new Texture { Width = tex.Tex0.Width, Height = tex.Tex0.Height, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = pack.DecodeRgba(tex) };
                return key;
            }
            string Register(string key, string template, (string?, string, int, int, int, int) pass, string states)
            {
                (keyPasses.TryGetValue(key, out var set) ? set : keyPasses[key] = []).Add(pass);
                (keyTemplates.TryGetValue(key, out var ts) ? ts : keyTemplates[key] = []).Add(template);
                (keyStates.TryGetValue(key, out var ks) ? ks : keyStates[key] = []).Add(states);
                return key;
            }
            string? Key(MeshMaterial m)
            {
                if (m.ShaderIndex >= binds.Count) return null;
                var (template, names) = binds[m.ShaderIndex];
                if (template == "chrome" && CarDefinition.ChromeSetup(sdata, template, m.ShaderIndex) is { } chrome)
                {
                    string key = $"colour:chrome#__envmap__~brake{slot}.{m.ShaderIndex}";
                    var pc = CarDefinition.PreviewColour(template);
                    _slotTextures[key] = new Texture { Width = 1, Height = 1, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = [(byte)(pc.X * 255), (byte)(pc.Y * 255), (byte)(pc.Z * 255), 255] };
                    slotKeys[key] = ["__envmap__"];
                    texgenKeys[key] = chrome.Texgen;
                    return Register(key, template, ("noise_cn_lighttexgen_dc", "modulate2x", chrome.Color.R, chrome.Color.G, chrome.Color.B, chrome.Color.A), "3=65546,4=1,9=15");
                }
                if (names is not [var first, ..]) return null;
                if (0 < look && CarDefinition.RimBlurTextures(sdata, m.ShaderIndex) is { } blur) first = blur[look - 1];
                if (Image(first) is not { } image) return null;
                string k = image + "@" + template;
                _slotTextures[k] = _slotTextures[image];
                if (template == "brake_caliper")
                {
                    brakeKeys[k] = "caliper";
                    return Register(k, template, TemplateFirstPass(template), "3=65546,4=1,9=15");
                }
                // The discs: pass 1 writes the texture's alpha (GEQUAL AREF 1; a failing texel writes it without depth), pass
                // 2 lays `__specular__` by it through program 6, rig-lit: × the instance's own colour with its ambient lift on
                // `_no_glow` (FUN_003BA408), by the temperature on the others (white and 0 cold).
                bool glows = template != "bike_brake_rotor_no_glow";
                var colour = glows ? new Vector4(1, 1, 1, 0) : CarDefinition.RotorColour(sdata, m.ShaderIndex) ?? new Vector4(1, 1, 1, 0.2f);
                if (glows) brakeKeys[k] = template == "brake_rotor" ? "rotor" : "bikeRotor";
                maskedKeys[k] = new Vector4(0.8f, 0.5f, 0.5f, colour.W);
                maskedLit.Add(k);
                if (CarDefinition.SecondLayerTextures(sdata, m.ShaderIndex) is ["__specular__", ..]) maskedSpecular.Add(k);
                return Register(k, template, ("noise_cn_lighttexgen_dc", "modulate2x", (int)(colour.X * 255) & 0xFF, (int)(colour.Y * 255) & 0xFF, (int)(colour.Z * 255) & 0xFF, 255), "3=0,4=6,5=0,9=15");
            }
            return part with
            {
                MeshPath = part.MeshPath + (look == 0 ? "" : $"@look{look}"), Rim = look, Mesh = merged,
                MaterialTextures = merged.Materials.Select(Key).ToList(),
            };
        }

        // A rear exhaust tip (C-05; customisation.md "Rear exhaust tips"): slot `ExhaustRear` of `exhaust.ppf` (model object
        // +0xD4, FUN_002FC838), one mesh of `chrome` / `aa_chrome` (their registry colour is the car's ExhaustChromeColor:
        // FUN_00302A68 resolves the tip's own `chrome_color_r..a` slots, FUN_002F7E10 writes them) and `black_matte`.
        ModelPart? TipPart(int slot)
        {
            if (LoadSlot(ExhaustPath, slot).Parts.FirstOrDefault() is not { } part) return null;
            if (RebasedSlot(Ppf(ExhaustPath), slot) is not { } sdata || CarDefinition.ReadShaderBindings(sdata) is not { } binds) return null;
            var tstates = CarDefinition.ReadShaderStates(sdata);
            string? Key(MeshMaterial m)
            {
                if (m.ShaderIndex >= binds.Count) return null;
                var (template, names) = binds[m.ShaderIndex];
                string key;
                var pass = TemplateFirstPass(template);
                if (CarDefinition.ChromeSetup(sdata, template, m.ShaderIndex) is { } chrome && names is [var env, ..] && env is "__envmap__" or "__specular__")
                {
                    key = $"colour:exhaust_tip_{template}#{env}";
                    slotKeys[key] = [env];
                    texgenKeys[key] = chrome.Texgen;
                    (pass.R, pass.G, pass.B, pass.A) = chrome.Color;
                }
                else key = $"colour:exhaust_tip_{template}";
                if (tstates.TryGetValue(m.ShaderIndex, out var st) && st.TryGetValue(8, out uint bc) && !slotKeys.ContainsKey(key))
                    (pass.R, pass.G, pass.B, pass.A) = ((int)(bc & 0xFF), (int)(bc >> 8 & 0xFF), (int)(bc >> 16 & 0xFF), (int)(bc >> 24) * 2);
                var pc = slotKeys.ContainsKey(key) ? CarDefinition.PreviewColour(template) : Vector4.One;
                _slotTextures.TryAdd(key, new Texture { Width = 1, Height = 1, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = [(byte)(pc.X * 255), (byte)(pc.Y * 255), (byte)(pc.Z * 255), 255] });
                (keyPasses.TryGetValue(key, out var set) ? set : keyPasses[key] = []).Add(pass);
                (keyTemplates.TryGetValue(key, out var ts) ? ts : keyTemplates[key] = []).Add(template);
                (keyStates.TryGetValue(key, out var ks) ? ks : keyStates[key] = []).Add(st is null ? "" : string.Join(",", st
                    .Where(e => StateIds.Contains(e.Key)).OrderBy(e => e.Key).Select(e => $"{e.Key}={e.Value}")));
                return key;
            }
            return part with { MaterialTextures = part.Mesh.Materials.Select(Key).ToList() };
        }

        // A novelty head (G-12 `getheadj..m`, F-19; cheats.md): `shared_tex.ppf` slot 17 + DAT_00619D68, one rigid model
        // drawn by the rider draw FUN_002E97A8 through the model's vt+0x20 at the rider's `head` bone. Its templates:
        // `default_shiny` (the happy face: pass 2 `__envmap__`; the pumpkin: pass 2 `fx_rider_vinyl_dot`, the shared
        // texture), `chrome` with its own four arguments (the pumpkin's glow; binding `none`) and `lit_textured`
        // (program 15; the snowman's batches carry morph vectors, which the draw scales by FUN_002F4410's table).
        ModelPart? HeadPart(int slot)
        {
            if (LoadSlot(HeadPath, slot).Parts.FirstOrDefault() is not { } part) return null;
            var pack = Ppf(HeadPath);
            if (RebasedSlot(pack, slot) is not { } sdata || CarDefinition.ReadShaderBindings(sdata) is not { } binds) return part;
            var hstates = CarDefinition.ReadShaderStates(sdata);
            var named = pack.Textures(slot).Where(t => t.Name is not null).GroupBy(t => t.Name!, StringComparer.OrdinalIgnoreCase)
                .ToDictionary(g => g.Key, g => g.First(), StringComparer.OrdinalIgnoreCase);
            string? Named(string name)
            {
                if (named.TryGetValue(name, out var tex))
                {
                    string key = $"{HeadPath}#{slot}@{tex.ObjectOffset:x}";
                    if (!_slotTextures.ContainsKey(key))
                        _slotTextures[key] = new Texture { Width = tex.Tex0.Width, Height = tex.Tex0.Height, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = pack.DecodeRgba(tex) };
                    return key;
                }
                // A shared texture registered by name (FUN_003B5700: `texture/<name>.tex`).
                string path = $"texture/{name}.tex";
                if (!Exists(path)) return null;
                if (!_slotTextures.ContainsKey(path)) _slotTextures[path] = Texture.Read(ReadFile(path));
                return path;
            }
            string StatesOf(int si) => hstates.TryGetValue(si, out var ps)
                ? string.Join(",", ps.Where(e => StateIds.Contains(e.Key)).OrderBy(e => e.Key).Select(e => $"{e.Key}={e.Value}")) : "";
            void Register(string key, (string? Program, string TexCombine, int R, int G, int B, int A) pass, string template, string states)
            {
                (keyPasses.TryGetValue(key, out var set) ? set : keyPasses[key] = []).Add(pass);
                (keyTemplates.TryGetValue(key, out var ts) ? ts : keyTemplates[key] = []).Add(template);
                (keyStates.TryGetValue(key, out var ks) ? ks : keyStates[key] = []).Add(states);
            }
            var keys = part.Mesh.Materials.Select((m, k) =>
            {
                if (m.ShaderIndex >= binds.Count) return part.MaterialTextures[k];
                var (template, names) = binds[m.ShaderIndex];
                var pass = TemplateFirstPass(template);
                if (hstates.TryGetValue(m.ShaderIndex, out var st) && st.TryGetValue(8, out uint bc))
                    (pass.R, pass.G, pass.B, pass.A) = ((int)(bc & 0xFF), (int)(bc >> 8 & 0xFF), (int)(bc >> 16 & 0xFF), (int)(bc >> 24) * 2);
                // `chrome` with its own arguments (FUN_003BC230: instance +0x54): basecolor (r, g, b) × 255, alpha 0x80, the
                // rig's ambient lifted by the fourth; the binding `none` draws no texture (white).
                if (template == "chrome" && CarDefinition.ChromeSetup(sdata, template, m.ShaderIndex) is { } chrome)
                {
                    string key = $"colour:head_chrome~{chrome.Color.R},{chrome.Color.G},{chrome.Color.B}";
                    _slotTextures.TryAdd(key, new Texture { Width = 1, Height = 1, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = [255, 255, 255, 255] });
                    texgenKeys[key] = chrome.Texgen;
                    (pass.R, pass.G, pass.B, pass.A) = chrome.Color;
                    Register(key, pass, template, StatesOf(m.ShaderIndex));
                    return key;
                }
                string? own = names is [var first, ..] ? Named(first) : null;
                if (own is null) return part.MaterialTextures[k];
                if (template == "default_shiny" && CarDefinition.SecondLayerTextures(sdata, m.ShaderIndex) is [var map, ..])
                {
                    string key = $"{own}@default_shiny#{map}";
                    _slotTextures[key] = _slotTextures[own];
                    shinyKeys[key] = (false, map == "__specular__");
                    if (map is not ("__envmap__" or "__specular__") && Named(map) is { } mapKey) shinyTextureKeys[key] = mapKey;
                    Register(key, pass, template, StatesOf(m.ShaderIndex));
                    return key;
                }
                string litKey = $"{own}@{template}";
                _slotTextures[litKey] = _slotTextures[own];
                if (pass.Program == "cpv_distort_vtx_dc") headMorphKeys.Add(litKey);
                Register(litKey, pass, template, StatesOf(m.ShaderIndex));
                return litKey;
            }).ToList();
            return part with { MaterialTextures = keys };
        }

        ModelPart? RimPart(int slot, int matrix, int look = 0)
        {
            if (LoadSlot(RimPath, slot).Parts.FirstOrDefault() is not { } part) return null;
            var pack = Ppf(RimPath);
            // The rim model's level (the slot's lodgroup): its sub-meshes on matrix 0 are the rim, drawn with the wheel
            // bone; those on matrix 1 the spinner insert, drawn with the parts draw's second matrix (the axle turned by
            // the spinner angle, FUN_00304278; car-definition.md "Spinners", R-19). Without a lodgroup the slot's largest
            // mesh is the rim.
            if (SlotLevel(pack, slot, look == 0 ? 0 : 1) is { } level)
            {
                var meshes = pack.Meshes(slot).Where(m => level.Contains((m.Header, matrix))).Select(m => m.Mesh.ToMesh()).ToList();
                if (meshes.Count == 0) return null;
                var merged = MergeMeshes(meshes);
                part = part with { MeshPath = part.MeshPath + RimSuffix(look, matrix), Rim = look, Mesh = merged,
                    MaterialTextures = merged.Materials.Select(_ => part.MaterialTextures.FirstOrDefault()).ToList() };
            }
            else if (matrix != 0 || look != 0) return null;
            if (RebasedSlot(pack, slot) is not { } sdata || CarDefinition.ReadShaderBindings(sdata) is not { } binds) return part;
            var rstates = CarDefinition.ReadShaderStates(sdata);
            var named = pack.Textures(slot).Where(t => t.Name is not null).GroupBy(t => t.Name!, StringComparer.OrdinalIgnoreCase)
                .ToDictionary(g => g.Key, g => g.First(), StringComparer.OrdinalIgnoreCase);
            string? Named(string name)
            {
                if (!named.TryGetValue(name, out var tex)) return null;
                string key = $"{RimPath}#{slot}@{tex.ObjectOffset:x}";
                if (!_slotTextures.ContainsKey(key))
                    _slotTextures[key] = new Texture { Width = tex.Tex0.Width, Height = tex.Tex0.Height, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = pack.DecodeRgba(tex) };
                return key;
            }
            string StatesOf(int si) => rstates.TryGetValue(si, out var ps)
                ? string.Join(",", ps.Where(e => StateIds.Contains(e.Key)).OrderBy(e => e.Key).Select(e => $"{e.Key}={e.Value}")) : "";
            void Register(string key, string template, string states)
            {
                if (!keyPasses.TryGetValue(key, out var set)) keyPasses[key] = set = [];
                // Program 17's pass: the rig × mem 42 = the rim colour × 255 (alpha 0x80) under `texcombine modulate2x`.
                set.Add(("light_texgen_dc", "modulate2x", 255, 255, 255, 255));
                if (!keyTemplates.TryGetValue(key, out var ts)) keyTemplates[key] = ts = [];
                ts.Add(template);
                if (!keyStates.TryGetValue(key, out var ks)) keyStates[key] = ks = [];
                ks.Add(states);
                rimKeys.Add(key);
            }
            string OwnTag(int si) => CarDefinition.RimOwnColour(sdata, si) is { } oc
                ? FormattableString.Invariant($"~own({oc.X:R},{oc.Y:R},{oc.Z:R},{oc.W:R})") : "";
            void Own(string key, int si)
            {
                if (CarDefinition.RimOwnColour(sdata, si) is not { } oc) return;
                rimKeys.Remove(key);
                rimOwnKeys[key] = oc;
            }
            var keys = part.Mesh.Materials.Select((m, k) =>
            {
                if (m.ShaderIndex >= binds.Count) return part.MaterialTextures[k];
                var (template, names) = binds[m.ShaderIndex];
                if (template is "more_chrome_wheel_hi_lod" or "more_chrome_wheel_hi_lod_aa" && names is [var env, ..] && env is "__envmap__" or "__specular__")
                {
                    string key = $"colour:{template}#{env}" + OwnTag(m.ShaderIndex);
                    slotKeys[key] = [env];
                    texgenKeys[key] = new Vector4(0.8f, 0.5f, 0.5f, 0.2f);
                    Register(key, template, StatesOf(m.ShaderIndex));
                    Own(key, m.ShaderIndex);
                    if (!_slotTextures.ContainsKey(key))
                    {
                        var c = CarDefinition.PreviewColour(template);
                        _slotTextures[key] = new Texture { Width = 1, Height = 1, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = [(byte)(c.X * 255), (byte)(c.Y * 255), (byte)(c.Z * 255), (byte)(c.W * 255)] };
                    }
                    return key;
                }
                // `tex_overlay_chrome_wheel_hi_lod` (class 0x1B, draw FUN_003BDC50 as hi_lod): pass 1 (`texture %1`, the
                // first layer's `__envmap__` / `__specular__`) is the hi_lod chrome through program 17; pass 2 is a fresh
                // pass (FUN_002B1AF0 / FUN_002B19F8: microcode 0, layer byte +0x11 = 0, so `texgen passthru` / `texsrc 0`;
                // FUN_002B1BA0 rewrites the texgen and texcombine bytes per layer, FUN_002B1F40 only the pass's own states)
                // with `lighting none`: VU program 1's unlit branch 0x1B6, the second layer's texture × the +128 bytes · I ×
                // mem 42, where `basecolor` is inherited from the class draw (the rim colour × 255, alpha 0x80; neither pass
                // sets it) under `modulate` (× 128 / 255); normal blend by the texel alpha, `colorwrite rgb`.
                if (template == "tex_overlay_chrome_wheel_hi_lod" && names is [var oenv, ..] && oenv is "__envmap__" or "__specular__"
                    && CarDefinition.SecondLayerTextures(sdata, m.ShaderIndex) is [var overlay, ..] && Named(overlay) is { } otex)
                {
                    string key = otex + "@tex_overlay#" + oenv + OwnTag(m.ShaderIndex);
                    _slotTextures[key] = _slotTextures[otex];
                    maskedKeys[key] = new Vector4(0.8f, 0.5f, 0.5f, 0.2f);
                    if (oenv == "__specular__") maskedSpecular.Add(key);
                    rimOverlayKeys.Add(key);
                    Register(key, template, StatesOf(m.ShaderIndex));
                    Own(key, m.ShaderIndex);
                    return key;
                }
                string? own = names is [var first, ..] ? Named(first) : null;
                // `wheel_inner`, the rim's back plate, binds `none`: no texture, its instance's basecolor alone (below).
                if (names is ["none", ..])
                    _slotTextures.TryAdd(own = "none", new Texture { Width = 1, Height = 1, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = [255, 255, 255, 255] });
                if (0 < look && CarDefinition.RimBlurTextures(sdata, m.ShaderIndex) is { } blur) own = Named(blur[look - 1]) ?? own;
                // `default_shiny_rim(_no_alpha)` (class vtable 0x62F3C0, bucket 1; draw FUN_003BB378: FUN_003B5F50, vt+0x3C
                // FUN_003BB2D8 = pass 1's states (FUN_002B2118) and mem 53 = DAT_00618960 = (0.8, 0.2, 0.8, 1), no writer;
                // then the template): both passes run program 11. Pass 1 (`lighting dir`, `texgen passthru`) is its lit
                // branch 0x16D: the texture × min(rig, 1) × mem 42 (basecolor 255, `modulate2x`), its own states. Pass 2
                // (`texture %1`, the second layer's `__envmap__` / `__specular__`, `lighting none`, `texgen reflect`) is
                // its texgen branch 0xD3, program 7's word for word: (1, 1, 1, F) × mem 42 at 0.5 · (0.8 · clip.xy +
                // n_c.xy) + 0.5. `default_shiny_rim`: basecolor 64 64 64 127 under `modulate` → 32 / 128, `ps2blend Cs 0
                // Ad Cd` (added by pass 1's frame alpha); `_no_alpha`: basecolor 255 under `modulate` → 1, alpha
                // ⌊128 · F⌋, `ps2blend Cs Cd As Cd` (normal).
                if (template is "default_shiny_rim" or "default_shiny_rim_no_alpha" && own is not null
                    && CarDefinition.SecondLayerTextures(sdata, m.ShaderIndex) is [var smap, ..] && smap is "__envmap__" or "__specular__")
                {
                    string key = $"{own}@{template}#{smap}";
                    _slotTextures[key] = _slotTextures[own];
                    shinyKeys[key] = (template == "default_shiny_rim_no_alpha", smap == "__specular__");
                    if (!keyPasses.TryGetValue(key, out var set)) keyPasses[key] = set = [];
                    set.Add(("texgen_fresnel_dc", "modulate2x", 255, 255, 255, 255));
                    if (!keyTemplates.TryGetValue(key, out var ts)) keyTemplates[key] = ts = [];
                    ts.Add(template);
                    if (!keyStates.TryGetValue(key, out var ks)) keyStates[key] = ks = [];
                    ks.Add(StatesOf(m.ShaderIndex));
                    return key;
                }
                if (template == "more_chrome_wheel" && own is not null && CarDefinition.SecondLayerTextures(sdata, m.ShaderIndex) is [var map, ..]
                    && map is "__envmap__" or "__specular__")
                {
                    // The class draw FUN_003BE4D0 binds the second layer as pass 2's texture %1: the map or its reduced
                    // copy, through the same program-17 texgen.
                    string key = own + "@more_chrome_wheel" + (map == "__specular__" ? "#__specular__" : "") + OwnTag(m.ShaderIndex);
                    _slotTextures[key] = _slotTextures[own];
                    maskedKeys[key] = new Vector4(0.8f, 0.5f, 0.5f, 0.2f);
                    if (map == "__specular__") maskedSpecular.Add(key);
                    // Pass 1 (the base renderer, `colorwrite a`) writes %0's alpha; pass 2 (normal over ALWAYS, rgba)
                    // lays the lit map by it: the masked draw's states, as masked_chrome's.
                    Register(key, template, "3=0,4=1,9=15");
                    Own(key, m.ShaderIndex);
                    return key;
                }
                // The base renderer's lit templates (`wheel_inner`; `wheel_floating_poly` / `single_pass_wheel`, whose
                // class draw FUN_003BD628 only picks the spin-blur texture before the template draw): VU program 1's lit
                // branch, min(rig, 1) × the vertex colour / 255 × mem 42 (vu1.md "Program 1"). `davin_speed_reflector_insert`'s
                // draw FUN_003BD7E0 (then FUN_003BD628) sets `basecolor` (state 8) = (int)(c · 255) & 0xFF per channel, alpha
                // ((int)(a · 255) + 1) >> 1, from `rim_insert_color_r..a` (class defaults (1, 0.1, 0.1, 1)), which the car
                // update writes from the carcfg every frame: the defaults go out and the engine puts the car's colour in.
                bool insert = template == "davin_speed_reflector_insert";
                if (own is not null && TemplateFirstPass(template) is { Program: BuiltinDir } bp)
                {
                    if (insert)
                        (bp.R, bp.G, bp.B, bp.A) = (255, (int)(0.1f * 255) & 0xFF, (int)(0.1f * 255) & 0xFF, (((int)(1f * 255) + 1) >> 1) * 2);
                    else if (rstates.TryGetValue(m.ShaderIndex, out var bst) && bst.TryGetValue(8, out uint bbc))
                        (bp.R, bp.G, bp.B, bp.A) = ((int)(bbc & 0xFF), (int)(bbc >> 8 & 0xFF), (int)(bbc >> 16 & 0xFF), (int)(bbc >> 24) * 2);
                    string key = $"{own}@{template}~{bp.R},{bp.G},{bp.B},{bp.A}";
                    _slotTextures[key] = _slotTextures[own];
                    if (!keyPasses.TryGetValue(key, out var set)) keyPasses[key] = set = [];
                    set.Add(bp);
                    if (!keyTemplates.TryGetValue(key, out var ts)) keyTemplates[key] = ts = [];
                    ts.Add(template);
                    if (!keyStates.TryGetValue(key, out var ks)) keyStates[key] = ks = [];
                    ks.Add(TemplateStatesOf(template) is { MultiPass: false } ? StatesOf(m.ShaderIndex) : null);
                    if (insert) rimInsertKeys.Add(key);
                    return key;
                }
                return own ?? part.MaterialTextures[k];
            }).ToList();
            return part with { MaterialTextures = keys };
        }
        var embedded = PckMesh.FindEmbedded(data)
            .Where(h => lods is null || h < lods[1])                         // LOD 0 only
            .Select(h => (Header: h, Mesh: PckMesh.ReadAt(data, h).ToMesh()))
            .ToList();
        // Until the skeleton is decoded, skip meshes that are not in car space: the flat drop-shadow quad and
        // bone-local pieces (pop-up headlights, axle), which would otherwise sit at the origin.
        float[]? dropShadow = null;
        bool IsDropShadow(Mesh mesh) => mesh.Materials.Count > 0
            && mesh.Materials.All(m => shaderBindings is not null && m.ShaderIndex < shaderBindings.Count && shaderBindings[m.ShaderIndex].Template == "drop_shadow");
        var body = embedded.MaxBy(m => m.Mesh.Vertices.Count);
        float floor = body.Mesh is null ? float.MinValue : body.Mesh.Vertices.Min(v => v.Position.Y) - 0.05f;
        var meshNames = CarDefinition.MeshNames(data);
        // Bone-bound meshes are modelled in their bone's space: place them with the skeleton's rest pose.
        var meshBones = CarDefinition.MeshBones(data);
        var bones = CarDefinition.ReadSkeleton(data);
        var pose = bones is { } skeleton ? CarDefinition.RestPose(skeleton) : null;
        foreach (var (header, mesh) in embedded)
        {
            string name = meshNames.TryGetValue(header, out var n) ? n : $"0x{header:x}";
            // The drop shadow's quad (`neonglow.mesh` in 87 packs, `shadow.mesh`, `Shadow_Neon.mesh` … in 7): not part of
            // the body, the engine lays it on the ground (shadows.md "Car drop shadow", R-17).
            if (IsDropShadow(mesh))
            {
                dropShadow = [.. mesh.Materials.SelectMany(m => m.Triangles).Select(i => mesh.Vertices[i])
                    .SelectMany(v => new[] { v.Position.X, v.Position.Y, v.Position.Z, v.Uv.X, v.Uv.Y })];
                continue;
            }
            if (pose is not null && meshBones.TryGetValue(header, out int bone) && bone > 0 && bone < pose.Length)
            {
                parts.Add(new ModelPart($"{definition.Name}@0x{header:x} {name}", mesh, pose[bone], Colours(mesh), Lod: 0, Bone: bone));
                continue;
            }
            float minY = mesh.Vertices.Min(v => v.Position.Y), maxY = mesh.Vertices.Max(v => v.Position.Y);
            // Suspension parts are modelled relative to their bones and animated with the wheels.
            if (minY < floor || name.Contains("Suspension", StringComparison.OrdinalIgnoreCase))
            { warnings.Add($"{name}: suspension part hidden"); continue; }
            parts.Add(new ModelPart($"{definition.Name}@0x{header:x} {name}", mesh, Matrix4x4.Identity, Colours(mesh), Lod: lods is null ? null : 0,
                Bone: pose is not null && meshBones.TryGetValue(header, out int b0) && b0 == 0 ? 0 : null));
        }
        if (lods is null) warnings.Add("LOD descriptors not found; showing every embedded mesh.");
        // The medium and low levels: each descriptor's meshes, placed on their bones (car-definition.md "LOD selection").
        if (lods is not null && pose is not null)
            for (int level = 1; level < 3; level++)
                foreach (var (header, bone) in CarDefinition.LodMeshes(data, level))
                {
                    var mesh = PckMesh.ReadAt(data, header).ToMesh();
                    if (mesh.Vertices.Count == 0 || IsDropShadow(mesh)) continue;
                    string name = meshNames.TryGetValue(header, out var n) ? n : $"0x{header:x}";
                    var at = bone > 0 && bone < pose.Length ? pose[bone] : Matrix4x4.Identity;
                    parts.Add(new ModelPart($"{definition.Name}@0x{header:x} {name}", mesh, at, Colours(mesh), Lod: level, Bone: bone >= 0 && bone < pose.Length ? bone : null));
                }

        // Body parts (customisation.md "Body parts"): every part of the model's slot tables, tagged with its `.carcfg`
        // key and index; the engine draws the one the car's config selects (FUN_00302478 hides the rest). A part file
        // is named by its node path and its mesh (`vroot_<bone>_<node>_<mesh>_geo…`, `<node>_geo`). The blowers (`BlowerIdx`, the `mscp_*` roots; `lv0..2` are kit
        // levels, each its own index) tag their files the same way.
        var slotParts = CarDefinition.ReadParts(data).ToList();
        // The LOD descriptors give each mesh's level and bone, and the draw mask hides a bone with its table node, so
        // every table node on the bone's parent chain owns the file (GU-110; the 300C's `lonsht1_dub_300c` hangs on `body_chpd_300c`, BodyIdx 1; the
        // Ducati Smart's `ext_*` and the Lux's `exhaust_*` on the side-exhaust node, ExhaustSide 0).
        // The name cannot decide it: a part may use another's mesh (the GTO's `mbumf9_…_mbumf8_…_geo1`, FrontBumperIdx
        // 9 only). It is read, as whole `_`-separated words, only for a file no descriptor lists.
        var meshLodBones = CarDefinition.MeshLodBones(data);
        var skeletonBones = bones;
        foreach (var e in pkg.Entries.DistinctBy(e => e.Name).Where(e => e.Name.EndsWith(".mesh.pck", StringComparison.OrdinalIgnoreCase)))
        {
            string file = Path.GetFileName(e.Name);
            string stem = "_" + file[..^".mesh.pck".Length] + "_";
            // Every table node on the bone's path (a part nested in another, e.g. a grill under the stock hood, hides
            // with either: FUN_00302478 drops each unselected node).
            List<(string Key, int Index, string Node)> owners;
            if (skeletonBones is not null && meshLodBones.TryGetValue(file[..^".pck".Length], out var lb))
            {
                var chain = new List<string>();
                for (int k = lb.Bone; k >= 0 && k < skeletonBones.Count && chain.Count < 64; k = skeletonBones[k].Parent) chain.Add(skeletonBones[k].Name);
                owners = slotParts.Where(p => chain.Contains(p.Node, StringComparer.OrdinalIgnoreCase)).ToList();
            }
            else owners = slotParts.Where(p => stem.Contains($"_{p.Node}_", StringComparison.OrdinalIgnoreCase)).ToList();
            // The pop-up headlights are drawn whatever the config, at the rest pose (GU-109).
            owners.RemoveAll(o => o.Key == CarDefinition.PopupHeadlights && owners.Count > 1);
            // A pop-up headlight file keeps its bone's tag (key PopupHeadlights, the +0x2DD4 entry) though the config
            // never hides it: the camera volume of kind 12 hides the bound entry's (R-27).
            var slots = owners.Count > 0 ? owners.Select(o => (o.Key, o.Index)).ToList() : null;
            if (owners.Count == 0)
            {
                if (slotParts.Count > 0) warnings.Add($"{file}: no slot node; drawn only if stock by name");
                if (!file.Contains("_stk_", StringComparison.OrdinalIgnoreCase) && !file.Contains("stock", StringComparison.OrdinalIgnoreCase)) continue;
            }
            var mesh = PckMesh.Read(pkg.Read(e)).ToMesh();
            // The level of the LOD descriptor that lists the file's mesh (GU-108); by name only for a file no descriptor lists.
            int lod = meshLodBones.TryGetValue(file[..^".pck".Length], out var dl) ? dl.Lod
                : stem.Contains("_mlod_", StringComparison.OrdinalIgnoreCase) ? 1 : stem.Contains("_llod_", StringComparison.OrdinalIgnoreCase) ? 2 : 0;
            // A file is modelled in its bone's space like the pack's own meshes (the lodgroup draw FUN_002A7EF8 loads each
            // sub-mesh's bone matrix, its header byte +6): placed on the bone's rest pose (R-19; e.g. the 350Z's hoods
            // on `hd_*` under `hood` at (0, 0.913, −0.695)). A file no descriptor lists stays in car space.
            int? fileBone = pose is not null && meshLodBones.TryGetValue(file[..^".pck".Length], out var fb) && fb.Bone >= 0 && fb.Bone < pose.Length ? fb.Bone : null;
            parts.Add(new ModelPart(e.Name, mesh, fileBone is int fbn ? pose![fbn] : Matrix4x4.Identity, Colours(mesh), Lod: lods is null ? null : lod, Slots: slots, Bone: fileBone));
        }
        // Wheels: tyre and rim from the shared tire.ppf/rim.ppf, chosen and sized by the car's stock .carcfg
        // (rim diameter, tyre model/profile/width per axle), placed at each axle and mirrored for the right side.
        var wheels = CarDefinition.FindWheelPositions(data);
        var bikeWidths = CarDefinition.ReadBikeWheelWidths(data);
        var exhaustTables = CarDefinition.ReadExhaustTables(data);
        var cameraVolumes = CarDefinition.ReadCameraVolumes(data);
        // Vehicle class 5 (chopper, `tune/vehicle/vehicle.lst`) selects the bike rim's radial scale 0.85, else 0.7.
        bool chopper = Exists("tune/vehicle/vehicle.lst") && VehicleListClass(System.Text.Encoding.Latin1.GetString(ReadFile("tune/vehicle/vehicle.lst")), carName) == "CHOPPER";
        var cfgPath = $"tune/vehicle/customdata/{carName}.carcfg";
        var cfg = Exists(cfgPath) ? CarConfig.Read(ReadFile(cfgPath)) : null;
        if (cfg is null) warnings.Add("No .carcfg; wheel sizes estimated from the axle height.");
        if (wheels.Count > 0 && Exists("resources/vehicle/tire.ppf"))
        {
            int? rimSlot = cfg is null ? StockRimSlot(carName) : RimSlot(cfg.RimModel) ?? StockRimSlot(carName);
            // The viewer shows the level-0 rim alone; the engine picks one look per wheel.
            var looks = Enumerable.Range(0, BakeCityLayers ? 1 : RimLooks);
            var rims = rimSlot is int rsl ? looks.Select(l => RimPart(rsl, 0, l)).OfType<ModelPart>().ToList() : [];
            var spinners = rimSlot is int ssl ? looks.Select(l => RimPart(ssl, 1, l)).OfType<ModelPart>().ToList() : [];
            var rim = rims.FirstOrDefault();
            if (rim is null) warnings.Add("No rim found.");
            foreach (var w in wheels)
            {
                // −Z is the front (the headlight tags' side); a bike's list is (front, rear) from FindBikeWheels.
                int axle = wheels.Count == 2 ? wheels.ToList().IndexOf(w) : w.Z < 0 ? 0 : 1;
                int tyreSlot = wheels.Count == 2 ? cfg?.BikeTyreSlot ?? 88 : cfg?.TyreSlot(axle) ?? 0;
                if (tyreSlot >= Ppf("resources/vehicle/tire.ppf").Slots.Count) tyreSlot = 0;
                var tyreParts = TyreParts(tyreSlot, BakeCityLayers ? [0] : TyreLooks);
                if (tyreParts.FirstOrDefault() is not { } tp) continue;
                foreach (var key in tyreParts.SelectMany(p => p.MaterialTextures).OfType<string>().Distinct())
                {
                    tyreKeys.Add(key);
                    keyPasses[key] = [TyrePass];
                    keyTemplates[key] = [TyreTemplate];
                }
                var b = Bounds(tp.Mesh);
                var centre = (b.Min + b.Max) / 2;
                float outer = Math.Max(b.Max.Y - b.Min.Y, b.Max.Z - b.Min.Z) / 2;
                float inner = tp.Mesh.Vertices.Min(v => new Vector2(v.Position.Y - centre.Y, v.Position.Z - centre.Z).Length());
                // The car draw (0x2F864C) scales the tyre model by (2 · width, diameter, diameter) from the config
                // (CarConfig.TyreWidth / TyreDiameter). Without a config the axle height is taken as the radius.
                float radial = cfg is not null ? cfg.TyreDiameter(axle) : outer > 0 ? w.Y / outer : 1;
                float widthScale = cfg is not null ? 2 * cfg.TyreWidth(axle) : radial;
                if (wheels.Count == 2 && bikeWidths is { } bw)
                {
                    // Bikes: the parts draw (FUN_00304278, +0xE4 set) multiplies the joint's x row by the car setup's
                    // constant 0.89 (vehicle +0x11D8, 0x2C59F0) × 4v for both tyre and rim, and the joint is (1, 2y, 2y)
                    // (FUN_002F6BF8): the tyre's radius is the hub height.
                    radial = 2 * w.Y;
                    widthScale = 0.89f * 4 * (axle == 0 ? bw.Front : bw.Rear);
                }
                else if (wheels.Count == 2)
                {
                    // Bikes: the vehicle model's +0xE4 byte is 1 (0 on every car), so the draw (0x2F85F0) uses the scales
                    // the setup FUN_002F6BF8 stores: (1, 2·y, 2·y) with y the wheel bone's rest height (whl_front from
                    // M+0x3824, whl_rear from M+0x3828; matrix element 10), i.e. the tyre's radius is the hub height.
                    radial = 2 * w.Y;
                    widthScale = 1;
                }
                // The right wheel bone is turned by π about y (FUN_002F8580's FUN_0023F2D0), not mirrored, so its tyre, rim
                // and spinner keep their handedness; the caliper's copy of the axle bone has row 0 negated (0x305994).
                var turn = w.X > 0 ? Matrix4x4.CreateScale(-1, 1, -1) : Matrix4x4.Identity;
                var mirror = w.X > 0 ? Matrix4x4.CreateScale(-1, 1, 1) : Matrix4x4.Identity;
                var t = Matrix4x4.CreateTranslation(-centre) * Matrix4x4.CreateScale(widthScale, radial, radial) * turn * Matrix4x4.CreateTranslation(w);
                parts.AddRange(tyreParts.Select(p => p with { Transform = t }));

                // The brake caliper (model +0xD0, FUN_00304278 0x30470C..): the `brake.ppf` model of BrakeMdlIdx at the
                // axle bone (it steers but does not spin): row 0 keeps the tyre's 2 · width, rows 1 and 2 are
                // min(RimSize, cap) × 0.0254, the cap by
                // the brake model (model +0x11C8: 0 → front 15 / rear 13, 1 and 2 → 17 / 15, 3 → 19 / 17). The game
                // draws it only on the viewing player's car (the engine hides it on the others).
                if (cfg is not null && wheels.Count != 2 && BrakePart(cfg.Int("BrakeMdlIdx")) is { } bp)
                {
                    int brake = cfg.Int("BrakeMdlIdx");
                    int cap = brake switch { 1 or 2 => 17, 3 => 19, _ => 15 } - (axle == 0 ? 0 : 2);
                    float s = Math.Min(cfg.Int($"RimSize{axle}", 18), cap) * 0.0254f;
                    parts.Add(bp with { Transform = Matrix4x4.CreateScale(widthScale, s, s) * mirror * Matrix4x4.CreateTranslation(w) });
                }

                // A bike's discs (the parts draw's two-wheeler loop, 0x305F9C): the same model on both sides of the wheel bone,
                // which it spins with. Rows 1 and 2 are the rotor size in inches; the axle row is +0x11D8 = 0.89 for the
                // right disc, at +v along the axle, and 0.89 again on its copy for the left one at −v (no mirroring).
                if (cfg is not null && wheels.Count == 2 && bikeWidths is { } dw && BikeRotors.Read(this, carName) is { } rotors)
                {
                    float v = axle == 0 ? dw.Front : dw.Rear, size = rotors.Size[axle] * 0.0254f;
                    // The sharp image, then the spin-blur ones (looks 2 and 3, as the rims').
                    foreach (int look in BakeCityLayers ? [0] : new[] { 0, 2, 3 })
                    {
                        if (BrakePart(cfg.Int("BrakeMdlIdx"), look) is not { } disc) break;
                        if (rotors.Right[axle])
                            parts.Add(disc with { Transform = Matrix4x4.CreateScale(0.89f, size, size) * Matrix4x4.CreateTranslation(w + new Vector3(v, 0, 0)) });
                        if (rotors.Left[axle])
                            parts.Add(disc with { Transform = Matrix4x4.CreateScale(0.89f * 0.89f, size, size) * Matrix4x4.CreateTranslation(w - new Vector3(v, 0, 0)) });
                    }
                }

                if (rim is not { } rp) continue;
                if (wheels.Count == 2 && bikeWidths is not null)
                {
                    // Bike rim: the tyre's matrix with its radial rows × vehicle +0x11D4 = 0.85 (chopper) or +0x11D0 = 0.7.
                    float rr = radial * (chopper ? 0.85f : 0.7f);
                    parts.AddRange(rims.Select(r => r with { Transform = Matrix4x4.CreateScale(widthScale, rr, rr) * turn * Matrix4x4.CreateTranslation(w) }));
                    continue;
                }
                if (cfg is not null && wheels.Count != 2)
                {
                    // The car parts draw (FUN_00304278, 0x3046EC / 0x30591C) draws the rim (model +0xCC) with the wheel's
                    // matrix after multiplying its two radial rows by the profile's rim-to-tyre ratio (FUN_002CA708 →
                    // DAT_00669840): same centre and width scale as the tyre, diameter × ratio = the rim's own size.
                    float ratio = CarConfig.ProfileRatios[Math.Clamp(cfg.Int($"TireProfile{axle}"), 0, CarConfig.ProfileRatios.Length - 1)];
                    // The spinner insert: the second matrix's radial rows take the same ratio (0x3046EC); placed like the rim.
                    parts.AddRange(rims.Concat(spinners).Select(r => r with { Transform = Matrix4x4.CreateScale(widthScale, radial * ratio, radial * ratio) * turn * Matrix4x4.CreateTranslation(w) }));
                    continue;
                }
                var rb = Bounds(rp.Mesh);
                var rc = (rb.Min + rb.Max) / 2;
                float rimRadius = Math.Max(rb.Max.Y - rb.Min.Y, rb.Max.Z - rb.Min.Z) / 2;
                // Rim size from the config (inches); without one, fill the tyre's inner opening.
                float target = cfg?.RimRadius(axle) is > 0 and var r ? r : inner * radial;
                float rs = rimRadius > 0 ? target / rimRadius : 1;
                // Seat the rim's outer face flush with the tyre's outer sidewall (not centred in the tyre).
                // Meshes are modelled for the left side (-X outward); the turn faces the right side outward.
                float tyreOuterX = (b.Min.X - centre.X) * widthScale;
                float rimOuterX = (rb.Min.X - rc.X) * rs;
                var seat = Matrix4x4.CreateTranslation(tyreOuterX - rimOuterX, 0, 0);
                parts.AddRange(rims.Select(r0 => r0 with { Transform = Matrix4x4.CreateTranslation(-rc) * Matrix4x4.CreateScale(rs) * seat * turn * Matrix4x4.CreateTranslation(w) }));
            }
        }
        else warnings.Add("Wheel positions not found.");

        // Effect locators: the model's outlet tables first (FUN_002ED808 reads them; some cars have no `carexhaust` node
        // names), then the named tags, the engine-smoke bones as `engine_smk_<k>` (from the model table +0x3154: only 42 of the
        // 94 packs name them so; particles.md "Damaged-engine smoke") and the side lists as `side<s>_exhaust<k>`.
        Dictionary<string, System.Numerics.Matrix4x4>? exhaustLocators = null;
        Dictionary<string, int>? exhaustBones = null;
        if (pose is not null)
        {
            var list = new List<(string Key, int Bone)>();
            if (exhaustTables is { } tt)
            {
                list.AddRange(tt.Plain.Select((bone, k) => ($"carexhaust{k}", bone)));
                list.AddRange(tt.Pairs.SelectMany((pair, n) => pair.Select((bone, k) => ($"b{n}_exhaust{k}", bone))));
            }
            var tagList = CarDefinition.ReadExhaustTags(data);
            list.AddRange(tagList.Select(t => (t.Key, t.Value)));
            // A glow tag's bone may carry a colour suffix in its own name (FUN_0030EF58 reads the bone name's last two
            // characters: `glow_coplight0` → bone `glow_coplight0_b`, `glow_side0` → `glow_side0_r`): the bone goes
            // out under its own name too.
            list.AddRange(tagList.Where(t => t.Key.StartsWith("glow_") && t.Value >= 0 && t.Value < bones!.Count && bones[t.Value].Name != t.Key && bones[t.Value].Name.StartsWith(t.Key + "_"))
                .Select(t => (bones![t.Value].Name, t.Value)));
            list.AddRange(CarDefinition.ReadEngineSmokeBones(data).Select((bone, k) => ($"engine_smk_{k}", bone)));
            if (CarDefinition.ReadHeadlightCone(data) is { } cone) list.Add(("headlight_cone", cone.Bone));
            if (exhaustTables is { } et)
                list.AddRange(et.Sides.SelectMany((l, side) => l.Take(Math.Clamp(et.SideCounts[side], 0, 4)).Select((bone, k) => ($"side{side}_exhaust{k}", bone))));
            exhaustLocators = list.Where(b => b.Bone >= 0 && b.Bone < pose.Length).GroupBy(b => b.Key).ToDictionary(g => g.Key, g => pose[g.First().Bone]);
            exhaustBones = list.Where(b => b.Bone >= 0 && b.Bone < pose.Length).GroupBy(b => b.Key).ToDictionary(g => g.Key, g => g.First().Bone);
        }
        // Switch shaders (customisation.md "Switch shaders"): a car-pack mesh's materials on a switch go out once per
        // sub-shader (the extra ones at the table's appended indices), each tagged like a body part with the `.carcfg`
        // key whose value picks it (the hood: `CarbonFiberHood`, sub-shader 1 when it is 1; the taillight casing:
        // `TaillightMaterialIdx`); the rest of the mesh stays as it was.
        if (CarDefinition.ShaderTableObjects(data) is { Switches.Count: > 0 } table && CarDefinition.ReadSwitchVariables(data) is { } vars)
        {
            string carDir = definition.Name[..(definition.Name.LastIndexOf('/') + 1)];
            var switchKeys = table.Switches
                .Select(sw => (sw.Index, sw.Subs, Key: sw.Variable == vars.Hood ? "CarbonFiberHood" : sw.Variable == vars.Taillight ? "TaillightMaterialIdx" : null))
                .Where(sw => sw.Key is not null).ToDictionary(sw => sw.Index);
            var split = new List<ModelPart>();
            foreach (var part in parts)
            {
                if (!part.MeshPath.StartsWith(carDir, StringComparison.OrdinalIgnoreCase) || !part.Mesh.Materials.Any(m => switchKeys.ContainsKey(m.ShaderIndex)))
                {
                    split.Add(part);
                    continue;
                }
                var rest = new Mesh { Vertices = part.Mesh.Vertices, Materials = part.Mesh.Materials.Where(m => !switchKeys.ContainsKey(m.ShaderIndex)).ToList() };
                if (rest.Materials.Count > 0) split.Add(part with { Mesh = rest, MaterialTextures = Colours(rest) });
                foreach (var group in part.Mesh.Materials.Where(m => switchKeys.ContainsKey(m.ShaderIndex)).GroupBy(m => m.ShaderIndex))
                {
                    var sw = switchKeys[group.Key];
                    for (int k = 0; k < sw.Subs.Length; k++)
                    {
                        var mesh = new Mesh { Vertices = part.Mesh.Vertices, Materials = group.Select(m => m with { ShaderIndex = sw.Subs[k] }).ToList() };
                        var slots = (part.Slots ?? []).Append((sw.Key!, k)).ToList();
                        split.Add(part with { MeshPath = $"{part.MeshPath}#{sw.Key}{k}", Mesh = mesh, MaterialTextures = Colours(mesh), Slots = slots });
                    }
                }
            }
            parts = split;
        }
        // Reuse the vehicle material resolver for all non-empty rim slots.
        // Keys in customwheels.txt count those slots, including bike rims.
        if (rimsOnly)
        {
            parts.Clear();
            int index = 0;
            var pack = Ppf(RimPath);
            for (int slot = 0; slot < pack.Slots.Count; slot++)
            {
                if (pack.Meshes(slot).Count == 0) continue;
                foreach (int look in Enumerable.Range(0, BakeCityLayers ? 1 : RimLooks))
                foreach (int matrix in new[] { 0, 1 })
                    if (RimPart(slot, matrix, look) is { } part)
                        parts.Add(part with {
                            MeshPath = $"rim.ppf#{index}" + RimSuffix(look, matrix),
                            Transform = Matrix4x4.Identity
                        });
                index++;
            }
            // The cars' brakes, which an upgrade changes (FUN_00330A70): BrakeMdlIdx 0..3, a caliper with its disc.
            for (int brake = 0; brake < 4; brake++)
                if (BrakePart(brake) is { } part)
                    parts.Add(part with { MeshPath = $"brake.ppf#{brake}", Transform = Matrix4x4.Identity });
        }
        if (tipsOnly)
        {
            parts.Clear();
            for (int slot = 0; slot < Ppf(ExhaustPath).Slots.Count; slot++)
                if (TipPart(slot) is { } part) parts.Add(part with { MeshPath = $"exhaust.ppf#{slot}", Transform = Matrix4x4.Identity });
        }
        if (headsOnly)
        {
            parts.Clear();
            for (int head = 0; head < Heads; head++)
                if (HeadPart(FirstHeadSlot + head) is { } part) parts.Add(part with { MeshPath = $"head#{head}", Transform = Matrix4x4.Identity });
        }
        var source = rimsOnly || tipsOnly || headsOnly
            ? new Model(headsOnly ? "vehicle:heads" : tipsOnly ? "vehicle:exhausts" : "vehicle:rims", new TypeFile { Shaders = [], Lods = [] }, "high", parts, warnings)
            : new Model($"{packagePath}:car", new TypeFile { Shaders = [], Lods = [] }, "high", parts, warnings) {
            SpawnShift = CarDefinition.ReadSpawnShift(data),
            DropShadow = dropShadow,
            DrivingRumble = CarDefinition.ReadDrivingRumble(data),
            ImpactShake = CarDefinition.ReadImpactShake(data),
            Exhausts = exhaustLocators,
            ExhaustRule = exhaustTables is { } er ? [er.Variants, er.SideFlag, .. er.SideCounts] : null,
            CameraVolumes = cameraVolumes.Volumes,
            PopupBound = cameraVolumes.PopupBound,
            VolumeWheels = CarDefinition.ReadVolumeWheels(data),
            Skeleton = bones?.Select(b => (b.Parent, CarDefinition.EulerMatrix(b.Rotation) with { Translation = b.Offset })).ToList(),
            BoneRig = bones is null ? null : CarDefinition.ReadBoneRig(data) is { } rig ? rig with { HalfRaise = string.Equals(carName, "vp_slr_mclaren_04", StringComparison.OrdinalIgnoreCase) } : null,
            ExhaustBones = exhaustBones,
            EmptyParts = slotParts.Where(p => p.Key != CarDefinition.PopupHeadlights && !parts.Any(q => q.Slots?.Contains((p.Key, p.Index)) == true)).ToList(),
            LodRule = CarDefinition.ReadLodDistances(data) is { } dist && CarDefinition.ReadLodSphere(data) is { } sphere ? [.. dist, .. sphere] : null,
        };
        return source with {
            // Program 15's batch entry (0x06 → 0x129) runs the same morph stage (0x13B..0x15A); only the heads' snowman
            // carries morph vectors, the car parts' +128 being the STROW fill.
            Morph = keyPasses.Where(kv => kv.Value.Count == 1 && kv.Value.First().Program == "specular2_dc").Select(kv => kv.Key)
                .Concat(headMorphKeys).ToHashSet(StringComparer.OrdinalIgnoreCase),
            VertexColour = keyPasses.Where(kv => kv.Value.Count == 1 && kv.Value.First().Program == BuiltinDir).Select(kv => kv.Key)
                .ToHashSet(StringComparer.OrdinalIgnoreCase),
            Slots = slotKeys,
            // A blend that writes Cs whatever the alpha (`black_matte`'s `ps2blend 0 0 As Cs 0`: (0 − 0)·As + Cs,
            // alphafunc always) draws opaque even with basecolor alpha 0 (the 350Z's full-carbon wing).
            Opaque = keyTemplates.Where(kv => kv.Value.All(TemplateOpaqueAnyAlpha)).Select(kv => kv.Key).ToHashSet(StringComparer.OrdinalIgnoreCase),
            Texgen = texgenKeys,
            PaintFresnel = paintFresnelKeys,
            Rubber = rubberKeys,
            Tyre = tyreKeys,
            Emissive = emissiveKeys,
            Lights = lightKeys,
            GlassMap = glassMapKeys,
            WindowFresnel = windowKeys,
            Carbon = carbonKeys,
            MaskedChrome = maskedKeys,
            MaskedSpecular = maskedSpecular,
            MaskedLit = maskedLit,
            RimOverlay = rimOverlayKeys,
            ShinyRim = shinyKeys,
            ShinyTexture = shinyTextureKeys,
            Brakes = brakeKeys,
            RimChrome = rimKeys,
            RimOwnColour = rimOwnKeys,
            RimInsert = rimInsertKeys,
            MaterialStates = keyStates.Where(kv => kv.Value.Count == 1 && kv.Value.First() is { Length: > 0 })
                .ToDictionary(kv => kv.Key, kv => (IReadOnlyDictionary<int, int>)kv.Value.First()!.Split(',').Select(e => e.Split('='))
                    .ToDictionary(e => int.Parse(e[0]), e => (int)uint.Parse(e[1])), StringComparer.OrdinalIgnoreCase),
            MaterialSweeps = keyBuckets.Where(kv => kv.Value.Count == 1 && kv.Value.First() >= 0)
                .ToDictionary(kv => kv.Key, kv => kv.Value.First(), StringComparer.OrdinalIgnoreCase),
            RigLit = keyPasses
                .Where(kv => kv.Value.Count == 1 && RigPrograms.Contains(kv.Value.First().Program ?? ""))
                .ToDictionary(kv => kv.Key, kv =>
                {
                    return LitScale(kv.Value.First());
                }, StringComparer.OrdinalIgnoreCase),
        };
    }

    /// <summary>mem 42 (basecolor × 1 / 128 under `modulate2x`, / 255 under `modulate`; alpha (a + 1) >> 1) in PS2 units.</summary>
    private static Vector4 LitScale((string? Program, string TexCombine, int R, int G, int B, int A) p)
    {
        float d = p.TexCombine == "modulate2x" ? 128f : 255f;
        return new Vector4(p.R / d, p.G / d, p.B / d, ((p.A + 1) >> 1) / 128f);
    }

    private const string TyrePath = "resources/vehicle/tire.ppf", TyreTemplate = "tire";
    /// <summary>`tire.shadert`: `specular2_dc`, `modulate2x`, basecolor 127 127 127 255.</summary>
    private static readonly (string? Program, string TexCombine, int R, int G, int B, int A) TyrePass = ("specular2_dc", "modulate2x", 127, 127, 127, 255);
    /// <summary>The looks exported per tyre, numbered as the rims': the still texture and the two spin-blur ones.</summary>
    private static readonly int[] TyreLooks = [0, 2, 3];

    /// <summary>
    /// A tyre's level-0 mesh (FUN_00304278 always asks for it) in each of `looks`: the class draw FUN_003BF000 binds the
    /// slot's `%s` while the wheel turns at most π / 8 a frame (instance +0x44), `%s_b1` up to π / 2 (+0x40), else
    /// `%s_b2`, a missing one falling back to the one before (setup FUN_003BEAF0).
    /// </summary>
    private List<ModelPart> TyreParts(int slot, IEnumerable<int> looks)
    {
        if (LoadSlot(TyrePath, slot).Parts.FirstOrDefault() is not { } part) return [];
        var pack = Ppf(TyrePath);
        if (SlotLevel(pack, slot, 0) is { } level && pack.Meshes(slot).Where(m => level.Contains((m.Header, 0))).Select(m => m.Mesh.ToMesh()).ToList() is { Count: > 0 } meshes)
            part = part with { Mesh = MergeMeshes(meshes) };
        var textures = pack.Textures(slot).Where(t => t.Name is not null).ToList();
        string? Image(string suffix) => textures.FirstOrDefault(t => suffix.Length == 0
            ? !System.Text.RegularExpressions.Regex.IsMatch(t.Name!, "_b[12]$", System.Text.RegularExpressions.RegexOptions.IgnoreCase)
            : t.Name!.EndsWith(suffix, StringComparison.OrdinalIgnoreCase)) is not { } tex ? null : Register(tex);
        string Register(PpfTexture tex)
        {
            string key = $"{TyrePath}#{slot}@{tex.ObjectOffset:x}@{TyreTemplate}";
            if (!_slotTextures.ContainsKey(key))
                _slotTextures[key] = new Texture { Width = tex.Tex0.Width, Height = tex.Tex0.Height, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = pack.DecodeRgba(tex) };
            return key;
        }
        string? still = Image(""), b1 = Image("_b1") ?? still, b2 = Image("_b2") ?? b1;
        return looks.Select(look => part with
        {
            MeshPath = $"{TyrePath}#{slot}" + (look == 0 ? "" : $"@look{look}"), Rim = look,
            MaterialTextures = part.Mesh.Materials.Select(_ => look switch { 0 => still, 2 => b1, _ => b2 }).ToList(),
        }).ToList();
    }

    /// <summary>A tyre slot alone in its three looks, for the engine's tyre library.</summary>
    public Model LoadTyre(int slot)
    {
        var parts = TyreParts(slot, TyreLooks);
        var keys = parts.SelectMany(p => p.MaterialTextures).OfType<string>().ToHashSet(StringComparer.OrdinalIgnoreCase);
        return new Model($"{TyrePath}#{slot}", new TypeFile { Shaders = [], Lods = [] }, "high", parts, [])
        {
            Tyre = keys,
            Opaque = TemplateOpaqueAnyAlpha(TyreTemplate) ? keys : new HashSet<string>(),
            Morph = keys,
            RigLit = keys.ToDictionary(k => k, _ => LitScale(TyrePass), StringComparer.OrdinalIgnoreCase),
        };
    }

    /// <summary>
    /// The pass a class-2 template material draws in, given its mesh slot (city.md "Class-2 templates"): the template's
    /// states replace the slot's (FUN_002B3B30 saves and restores exactly the template's state mask). Slot states
    /// (FUN_00256268; slots 2 / 3 start from the defaults, AFAIL KEEP): opaque ABE 1, Cs, ALWAYS, z write; additive
    /// ABE 1, add, ALWAYS, no z write; decal ABE 0, ALWAYS, z write; blend normal, GREATER 0xCC, AFAIL RGB only.
    /// Templates 5 hdr_object / 7 double_sided_hdr_object / 6 doublesided set blendset normal, alpharef 45 (AREF 22) and
    /// alphafunc GREATER (5 also alphablend 1); template 3 city_window_cutout sets ps2blend Cd Cs As Cs, alpharef 250
    /// (AREF 125), alphafunc LESS and failalpha RGB only (no alphablend: in the decal slot it writes Cs). Template 8
    /// doublesided_prop sets only cull none, the slots' own cull (the defaults'), and no template material is in a
    /// sky slot. Null keeps the slot. Each draws among its slot's meshes in mesh order (the renderer's pass groups).
    /// </summary>
    public static CityPass? TemplatePass(int template, CityPass slot) => (template, slot) switch
    {
        (5 or 6 or 7, CityPass.Opaque) => CityPass.TemplateOpaque,
        (5 or 6 or 7, CityPass.Additive) => CityPass.TemplateAdditive,
        (5, CityPass.Decal) => CityPass.TemplateDecalBlend,
        (6 or 7, CityPass.Decal) => CityPass.TemplateDecal,
        (5 or 6 or 7, CityPass.Blend) => CityPass.TemplateBlend,
        (3, CityPass.Opaque) => CityPass.TemplateCutout,
        // In the blend slot: the same states, drawn among the blend slot's meshes.
        (3, CityPass.Blend) => CityPass.TemplateCutoutBlend,
        // The decal slot's alphablend 0 stays (the template sets none): Cs, depth written only below AREF 125.
        (3, CityPass.Decal) => CityPass.TemplateCutoutDecal,
        _ => null,
    };

    /// <summary>The `Class` of a vehicle's `Vehicle { Name … Class … }` block in `vehicle.lst` (upper case), or null.</summary>
    internal static string? VehicleListClass(string text, string name)
    {
        int at = text.IndexOf(name, StringComparison.OrdinalIgnoreCase);
        while (at >= 0)
        {
            int end = text.IndexOf('}', at);
            string block = end < 0 ? text[at..] : text[at..end];
            var line = block.Split((char)10).Select(l => l.Trim()).FirstOrDefault(l => l.StartsWith("Class", StringComparison.Ordinal));
            if (line is not null && text[..at].TrimEnd().EndsWith("Name", StringComparison.Ordinal))
                return line["Class".Length..].Trim().ToUpperInvariant();
            at = text.IndexOf(name, at + name.Length, StringComparison.OrdinalIgnoreCase);
        }
        return null;
    }

    /// <summary>City instance objects: { vtable, centre x y z, radius, ptr, LOD mesh pointers... }.</summary>
    public const uint CityInstanceVtable = 0x0079FF88;
    public const uint CityPlacementTag = 0x007A00B8;   // placed instance of a shared (0x7A0090) definition
    public const uint CityInstanceDefTag = 0x007A0090;
    public const uint CitySkyTag = 0x007A0148;
    public const uint CityInstanceRecordTag = 0x0079FFB0;   // grid record drawing one 0x79FF88 instance

    /// <summary>City files that can be loaded whole ("resources/city/x.pck:city").</summary>
    public IEnumerable<string> CityPaths => _byPath.Keys
        .Where(k => k.StartsWith("resources/city/", StringComparison.OrdinalIgnoreCase) && k.EndsWith(".pck", StringComparison.OrdinalIgnoreCase))
        .Order(StringComparer.Ordinal).Select(k => k + ":city");

    /// <summary>
    /// Loads a city .pck: every city instance (vtable 0x0079FF88) placed at its centre, using its first
    /// (highest-detail) mesh. Untextured: city textures are GS memory images in TEXTURE.DAT .ppf packs.
    /// </summary>
    public Model LoadCity(string path)
    {
        var data = ReadFile(path);
        uint baseAddr = BitConverter.ToUInt32(data, 0);
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        var headers = PckMesh.FindEmbedded(data).ToHashSet();
        var cache = new Dictionary<(int Mesh, int LightSet), Mesh?>();
        var packs = new Dictionary<int, PckMesh?>();
        var parts = new List<ModelPart>();
        var warnings = new List<string>();
        int instances = 0, litParts = 0;

        // Textures: material IDs -> texture objects -> level-0 RGBA (resident, or streamed from the city .ppf).
        var materials = new CityMaterials(data);
        var allCityLevels = CityTextures.Find(data);
        var cityTextures = allCityLevels.Where(t => t.Level == 0).ToDictionary(t => t.ObjectOffset);
        var cityLevels = allCityLevels.ToLookup(t => t.ObjectOffset);
        PpfPack? pack = null;
        if (TextureArchive is not null)
        {
            if (CityTexturePack(TextureArchive, path) is { } pe)
                pack = new PpfPack(TextureArchive.Read(pe));
        }
        int texturedMaterials = 0, untexturedMaterials = 0;
        byte[]? Decode(int obj)
        {
            if (obj == CityMaterials.NoneTexture) return [255, 255, 255, 255];
            if (obj < 0 || !cityTextures.TryGetValue(obj, out var t)) return null;
            try { return CityTextures.DecodeRgba(data, t, pack); }
            catch (Exception ex) when (ex is InvalidDataException or InvalidOperationException or NotSupportedException) { return null; }
        }
        int bakedLayers = 0, windowLayersOmitted = 0;
        var layers = new Dictionary<string, LayeredMaterial>();
        var tints = new Dictionary<string, Vector4>();
        var waterKeys = new HashSet<string>();
        var overridePasses = new Dictionary<string, CityPass>();
        var overrideCounts = new Dictionary<string, int>();
        var cityScroll = new Dictionary<string, Vector2>();
        var cityBillboards = new HashSet<string>();
        var cityFrames = new Dictionary<string, (float, IReadOnlyList<string>)>();
        var templateKeys = new Dictionary<string, int>();
        var templateSlots = new Dictionary<string, int>();
        var namedMeshes = new Dictionary<int, string>();
        var namedPasses = new Dictionary<string, int>();
        var overrideSplits = new Dictionary<(int Mesh, int Table, int LightSet), List<(CityPass? Pass, Mesh Mesh, List<string?> Textures)>>();
        string? RawTexture(int obj)
        {
            string key = $"{path}#tex{obj:x}";
            if (_slotTextures.ContainsKey(key)) return key;
            if (Decode(obj) is not { } rgba) return null;
            var (tw, th) = obj == CityMaterials.NoneTexture ? (1, 1) : (cityTextures[obj].Tex0.Width, cityTextures[obj].Tex0.Height);
            var lower = obj == CityMaterials.NoneTexture ? [] : CityTextures.DecodeLowerLevels(data, cityLevels[obj], pack);
            // The 16 × 16 thumbnail (root +0x228) the game swaps in by object distance, with the level count that
            // gates it (GU-111).
            int thumb = obj == CityMaterials.NoneTexture ? 0 : CityThumbnails.Index(data, obj);
            _slotTextures[key] = new Texture
            {
                Width = tw, Height = th, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = rgba, RgbaLevels = lower,
                Thumbnail = thumb > 0 ? CityThumbnails.Read(data, thumb) : null,
                LevelCount = obj == CityMaterials.NoneTexture ? 0 : CityThumbnails.LevelCount(data, obj),
            };
            return key;
        }
        // Materials are resolved in the record's variant table (CityMaterials); a variant entry that is table 0's
        // shader object keeps the plain key, so shared materials stay one material.
        string? TextureFor(int materialId, int table)
        {
            if (materials.Shader(materialId, table) is not { } shader) return null;
            int obj = materials.ShaderObject(materialId, table);
            string key = table <= 0 || obj == materials.ShaderObject(materialId, 0) ? $"{path}#mat{materialId}" : $"{path}#mat{materialId}@{obj:x}";
            if (_slotTextures.ContainsKey(key)) return key;
            if (!BakeCityLayers)
            {
                if (RawTexture(shader.BaseTexture) is not { } baseKey) return null;
                _slotTextures[key] = _slotTextures[baseKey];
                if (shader.Kind is CityShaderKind.Simple or CityShaderKind.Card && shader.Tint != Vector4.One) tints[key] = shader.Tint;
                if (shader.Kind == CityShaderKind.Water) { waterKeys.Add(key); overridePasses[key] = CityPass.Water; }
                if (shader.UvScroll != Vector2.Zero) cityScroll[key] = shader.UvScroll;
                if (shader.Kind == CityShaderKind.Card) cityBillboards.Add(key);
                if (shader.Frames.Count > 1 && shader.Frames.Select(RawTexture).ToList() is var frameKeys && frameKeys.All(k => k is not null))
                    cityFrames[key] = (shader.FrameRate, frameKeys!);
                if (shader.Template >= 0) templateKeys[key] = shader.Template;
                if (shader.UvScrollProblem is { } problem) warnings.Add($"material {materialId}: UV waveform not decoded ({problem})");
                // City road reflectors (shaderlib/city/road_reflector.shadert): their state mask +0x2C = 0x339 sets
                // cull, blend (ps2blend 0 0 As Cs 0 = Cs: overwrite), alphafunc always, alpharef, basecolor (white) and
                // colorwrite; depth write and fog stay the slot's (the additive slot: no z write, fog).
                if (materials.NamedTemplate(materialId, table) == "road_reflector.shadert") overridePasses[key] = CityPass.Overwrite;
                if (shader.Kind != CityShaderKind.Simple && RawTexture(shader.LayerTexture) is { } layerKey)
                    layers[key] = new LayeredMaterial(shader.Kind, layerKey, shader.Tint, shader.LayerScale);
                return key;
            }
            var baseRgba = Decode(shader.BaseTexture);
            if (baseRgba is null) return null;
            int w = 1, h = 1;
            if (shader.BaseTexture != CityMaterials.NoneTexture) (w, h) = (cityTextures[shader.BaseTexture].Tex0.Width, cityTextures[shader.BaseTexture].Tex0.Height);
            var layer = Decode(shader.LayerTexture);
            if (layer is not null && shader.Kind == CityShaderKind.Detail)
            {
                var lt = cityTextures[shader.LayerTexture].Tex0;
                (baseRgba, w, h) = CityShaderBake.Detail(baseRgba, w, h, layer, lt.Width, lt.Height, shader.LayerScale);
                bakedLayers++;
            }
            else if (shader.Kind == CityShaderKind.Window)
            {
                // The window layer needs the second UV set per pixel; baked output keeps the base pass only.
                baseRgba = CityShaderBake.WindowBase(baseRgba);
                windowLayersOmitted++;
            }
            _slotTextures[key] = new Texture
            {
                Width = w, Height = h, Format = TexFormat.PA8, Flags = 0, Flags2 = 0, Palette = [], Mips = [], Rgba = baseRgba,
            };
            return key;
        }
        var meshTextures = new Dictionary<(int Mesh, int Table), List<string?>>();
        var lightHistogram = new long[256];
        // Vertex colours: the root's colour table recoloured by the variant's Hue / Saturation / Value (city.md
        // "Colour table"); the variant's lighting parFileIO is tune/<city>_<time>_<weather>.parfileio (FUN_00257898).
        Vector4[]? colourTable = null;
        if (CityColourTable.ReadSource(data) is { } source)
        {
            string lighting = $"tune/{Path.GetFileNameWithoutExtension(path)}.parfileio";
            if (Exists(lighting) && CityColourTable.ReadHsv(System.Text.Encoding.ASCII.GetString(ReadFile(lighting))) is { } hsv)
                colourTable = CityColourTable.Apply(source, hsv.Hue, hsv.Saturation, hsv.Value);
            else
            {
                colourTable = source;
                warnings.Add($"{lighting}: no Hue / Saturation / Value; colour table used unadjusted");
            }
        }
        uint tagDelta = CityTags.Delta(data);
        // Each instance is drawn through one 0x1C-byte grid record (FUN_0024C548; tag 0x79FFB0 = its vtable at record
        // +0x10, 4-aligned): tag -4 (record +0x0C) -> the instance object (its 0x79FF88 tag at +0x28), tag -6 (record
        // +0x0A) = the material variant table (FUN_0024C330). One record per instance in all four cities.
        var instanceTables = new Dictionary<int, (int Table, float Radius, int Record)>();
        // The PVS (root +0x1C, FUN_0025B988): +0x00 / +0x04 instance / placement counts, +0x08 / +0x0C arrays of
        // pointers to every instance grid record / placement record; its cell lists index these arrays (R-06).
        var pvsIndex = new Dictionary<int, (int Kind, int Index)>();
        uint pvsPtr = BitConverter.ToUInt32(data, 0x80 + 0x1C);
        if (pvsPtr >= baseAddr && Reb(pvsPtr) + 0x10 <= data.Length)
        {
            int pv = Reb(pvsPtr);
            for (int kind = 0; kind < 2; kind++)
            {
                uint count = BitConverter.ToUInt32(data, pv + 4 * kind), array = BitConverter.ToUInt32(data, pv + 8 + 4 * kind);
                if (array < baseAddr || Reb(array) + 4L * count > data.Length) continue;
                for (int i = 0; i < count; i++)
                {
                    uint rec = BitConverter.ToUInt32(data, Reb(array) + 4 * i);
                    if (rec >= baseAddr) pvsIndex[Reb(rec)] = (kind, i);
                }
            }
        }
        for (int o = 0x84; o + 4 <= data.Length; o += 4)
        {
            if (BitConverter.ToUInt32(data, o) != CityInstanceRecordTag + tagDelta) continue;
            uint ip = BitConverter.ToUInt32(data, o - 4);
            if (ip < baseAddr + 0x80 || ip - baseAddr + 0x80 + 0x2C > (uint)data.Length) continue;
            int tag = Reb(ip) + 0x28;
            if (BitConverter.ToUInt32(data, tag) == CityInstanceVtable + tagDelta) instanceTables[tag] = (data[o - 6], BitConverter.ToSingle(data, o + 8), o - 0x10);
        }
        for (int o = 0x80; o + 0x40 <= data.Length; o += 8)
        {
            if (BitConverter.ToUInt32(data, o) != CityInstanceVtable + tagDelta) continue;
            var centre = new Vector3(BitConverter.ToSingle(data, o + 4), BitConverter.ToSingle(data, o + 8), BitConverter.ToSingle(data, o + 12));
            if (!float.IsFinite(centre.X) || centre.Length() > 20000) continue;
            // Mesh slots +0x14..+0x24 are separate geometry layers of the block (not LODs), each drawn in its own
            // render pass (see CityPass). Draw them all.
            var meshes = MeshSlots(o);
            if (meshes.Count == 0) continue;
            instances++;
            // The draw FUN_0024BDA8 measures distance to the record's radius (vt+0x14 FUN_005BB8F0: tag +0x08) around
            // this centre (GU-111); the sphere is exported for the city-texture thumbnail switch.
            var (instanceTable, instanceRadius, instanceRecord) = instanceTables.GetValueOrDefault(o, (0, float.NaN, -1));
            (int, int)? instancePvs = pvsIndex.TryGetValue(instanceRecord, out var ip) ? ip : null;
            Vector4? instanceSphere = float.IsFinite(instanceRadius) ? new Vector4(centre, instanceRadius) : null;
            foreach (var (mesh, pass, reflected) in meshes) AddPart(mesh, Matrix4x4.CreateTranslation(centre), pass, instanceTable, instanceSphere, instancePvs, reflected: reflected);
        }

        // Placed instanced buildings: 0x60-byte records (FUN_002571D0) whose tag 0x7A00B8 is the run-time vtable at
        // record +0x10, so relative to the tag: -4 (record +0x0C) -> definition (the draw FUN_00256E30 passes it to
        // FUN_00256FB8), +0x08 radius, +0x10 3x3 rotation (rows) and +0x34 translation (the 4x3 matrix at record
        // +0x20), +0x40 world centre (vt+0x10 returns record +0x50). Tag +0x5C is the next record's definition. The
        // definition is an instance object whose vtable (0x7A0090 tag) sits at +0x28 (FUN_0024C138), followed by
        // { local centre, radius, +0x14.. mesh slots, +0x48 name }; in all four cities every placement resolves so and
        // the definition's local centre through the matrix lands on the record's world centre.
        int placements = 0;
        for (int o = 0x88; o + 0x60 <= data.Length; o += 8)
        {
            if (BitConverter.ToUInt32(data, o) != CityPlacementTag + tagDelta) continue;
            uint defPtr = BitConverter.ToUInt32(data, o - 4);
            if (defPtr < baseAddr + 0x80 || defPtr - baseAddr + 0x80 + 0x28 + 0x40 > (uint)data.Length) continue;
            int obj = Reb(defPtr) + 0x28;
            if (BitConverter.ToUInt32(data, obj) != CityInstanceDefTag + tagDelta) obj = -1;
            if (obj < 0) continue;
            var defMeshes = MeshSlots(obj);
            if (defMeshes.Count == 0) continue;
            float F(int k) => BitConverter.ToSingle(data, o + k);
            var transform = new Matrix4x4(
                F(0x10), F(0x14), F(0x18), 0,
                F(0x1C), F(0x20), F(0x24), 0,
                F(0x28), F(0x2C), F(0x30), 0,
                F(0x34), F(0x38), F(0x3C), 1);
            if (!float.IsFinite(transform.M41) || new Vector3(transform.M41, transform.M42, transform.M43).Length() > 20000) continue;
            // The draw uploads that matrix alone (FUN_002ADAF8: four V3-32 rows), and definition meshes are already in
            // definition space around their local centre (bounding-box middle = local centre), unlike 0x79FF88
            // instances, whose meshes are centre-relative and drawn translated by the centre (vt+0x18 -> +0x2C).
            placements++;
            int placementTable = data[o - 6];   // record +0x0A: the material variant table
            // FUN_00256E30's sphere: tag +0x08 radius around the tag +0x40 world centre (GU-111).
            var placementSphere = new Vector4(F(0x40), F(0x44), F(0x48), F(0x08));
            // The record starts 0x10 before its tag (the run-time vtable); the PVS's placement array points at it.
            (int, int)? placementPvs = pvsIndex.TryGetValue(o - 0x10, out var pp) ? pp : null;
            // Tag +0x0C: the placement's index for its definition = its baked light set (FUN_00256E30 passes record +0x1C).
            int lightSet = BitConverter.ToInt32(data, o + 0x0C);
            foreach (var (mesh, pass, reflected) in defMeshes) AddPart(mesh, transform, pass, placementTable, placementSphere, placementPvs, lightSet, reflected);
        }

        // Reflected: slot +0x14, the mesh the car environment map draws (FUN_0024C970(object +0x2C, 1, 0) falls back to
        // it, as no pack has a second-LOD one; GU-126).
        List<(int Mesh, CityPass Pass, bool Reflected)> MeshSlots(int obj)
        {
            var list = new List<(int, CityPass, bool)>();
            for (int f = 0x14; f <= 0x24; f += 4)
            {
                uint p = BitConverter.ToUInt32(data, obj + f);
                if (p < baseAddr || p - baseAddr + 0x80 >= (uint)data.Length || !headers.Contains(Reb(p))) continue;
                // FUN_0024C330 / FUN_00256FB8: +0x14 and +0x20 in pass 8, +0x18 in pass 2, +0x1C in pass 4, +0x24 in pass 0x40.
                var pass = f switch { 0x14 => CityPass.Decal, 0x18 => CityPass.Opaque, 0x1C => CityPass.Additive, 0x20 => CityPass.Decal, _ => CityPass.Blend };
                if (!list.Exists(x => x.Item1 == Reb(p))) list.Add((Reb(p), pass, f == 0x14));
            }
            return list;
        }

        // Sky hat: { tag 0x7A0148, +4 -> "skyhat", +0x0C u32 count, +0x10 -> meshes[count] } (4-byte aligned).
        for (int o = 0x80; o + 0x20 <= data.Length; o += 4)
        {
            if (BitConverter.ToUInt32(data, o) != CitySkyTag + tagDelta) continue;
            // The main view draws only the first mesh (FUN_0025BF50 -> FUN_0025C1E8 with param_5 = 1 selects object
            // +0x34 = pack +0x10); the second (+0x38) is the sky for reflections (0x561EDC mirrored, 0x56354C). The
            // rotation (layer 0 angle, pack +0x30, speed `layer0`) and `offset` are 0 in every variant.
            uint p = BitConverter.ToUInt32(data, o + 0x10);
            if (BitConverter.ToUInt32(data, o + 0x0C) > 0 && p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length && headers.Contains(Reb(p)))
                AddPart(Reb(p), Matrix4x4.Identity, CityPass.Sky, materials.SkyTable);   // FUN_0025C1E8: root +0x10's table
            // The second mesh (pack +0x14 = object +0x38): FUN_0025C1E8 with param_5 = 0, drawn by the car environment
            // map (FUN_00562F68 at 0x56354C) with the same table.
            uint p2 = BitConverter.ToUInt32(data, o + 0x14);
            if (BitConverter.ToUInt32(data, o + 0x0C) > 1 && p2 >= baseAddr && p2 - baseAddr + 0x80 < (uint)data.Length && headers.Contains(Reb(p2)))
                AddPart(Reb(p2), Matrix4x4.Identity, CityPass.SkyReflect, materials.SkyTable);
        }

        void AddPart(int mesh, Matrix4x4 transform, CityPass pass, int table, Vector4? sphere = null, (int, int)? pvs = null, int lightSet = 0, bool reflected = false)
        {
            if (!packs.TryGetValue(mesh, out var pm))
            {
                try
                {
                    pm = PckMesh.ReadAt(data, mesh);
                    foreach (var b in pm.Materials.SelectMany(x => x.Batches))
                        if (b.Light is { } li)
                            foreach (var w in li) lightHistogram[w]++;
                }
                catch (InvalidDataException ex) { pm = null; warnings.Add($"mesh 0x{mesh:x} not decoded: {ex.Message}"); }
                packs[mesh] = pm;
            }
            // Meshes without light sets (colours of their own) are one mesh for every placement.
            if (pm is null || pm.LightSets.Count == 0) lightSet = 0;
            else
            {
                litParts++;
                if (lightSet < 0 || lightSet >= pm.LightSets.Count)
                {
                    warnings.Add($"mesh 0x{mesh:x}: light set {lightSet} of {pm.LightSets.Count}; set 0 used");
                    lightSet = 0;
                }
            }
            if (!cache.TryGetValue((mesh, lightSet), out var m))
            {
                m = pm?.ToMesh(colourTable, lightSet);
                // Sets differ in colour only: the exporter shares set 0's other streams and its indices.
                if (m is not null && lightSet > 0)
                {
                    if (!cache.TryGetValue((mesh, 0), out var first)) cache[(mesh, 0)] = first = pm!.ToMesh(colourTable);
                    m = new Mesh { Vertices = m.Vertices, Materials = first!.Materials, Geometry = first.Vertices };
                }
                cache[(mesh, lightSet)] = m;
            }
            if (m is null) return;
            // The sky's batches have no light index but one constant colour at +128 (STROW, masked V4-8; the only city
            // meshes with one), which the program scales by 1 / 255 (vu1.md "byte · I") before mem 42 = 128: 255 is the
            // neutral 1, where PckMesh reads 128 as 1.
            if (pass is CityPass.Sky or CityPass.SkyReflect)
                m = new Mesh
                {
                    Vertices = m.Vertices.Select(v => v with { Colour = new Vector4(new Vector3(v.Colour.X, v.Colour.Y, v.Colour.Z) * (128f / 255f), v.Colour.W) }).ToList(),
                    Materials = m.Materials,
                };
            if (!meshTextures.TryGetValue((mesh, table), out var texList))
            {
                var ids = materials.MaterialIds(mesh);
                texList = m.Materials.Select((_, k) => k < ids.Count ? TextureFor(ids[k], table) : null).ToList();
                foreach (var id in ids)
                    if (materials.NamedTemplate(id, table) is { } nt && nt != "water.shadert") namedMeshes[mesh] = nt;
                texturedMaterials += texList.Count(t => t is not null);
                untexturedMaterials += texList.Count(t => t is null);
                meshTextures[(mesh, table)] = texList;
            }
            // Materials whose own render states replace the slot's (city.md "Water", "Road reflectors") draw in their
            // own pass; a mesh mixing them with other materials is split by material.
            if (namedMeshes.TryGetValue(mesh, out var named)) namedPasses[$"{named} {pass}"] = namedPasses.GetValueOrDefault($"{named} {pass}") + 1;
            foreach (var t in texList)
                if (t is not null && templateKeys.TryGetValue(t, out var ti)) templateSlots[$"t{ti} {pass}"] = templateSlots.GetValueOrDefault($"t{ti} {pass}") + 1;
            CityPass? Override(string? t) => t is null ? null
                : overridePasses.TryGetValue(t, out var op) ? op
                : templateKeys.TryGetValue(t, out var ti) ? TemplatePass(ti, pass) : null;
            var groups = Enumerable.Range(0, m.Materials.Count).GroupBy(k => k < texList.Count ? Override(texList[k]) : null).ToList();
            if (groups.Count == 1 && groups[0].Key is { } only)
            {
                overrideCounts[$"{only} from {pass}"] = overrideCounts.GetValueOrDefault($"{only} from {pass}") + 1;
                pass = only;
            }
            else if (groups.Count > 1)
            {
                if (!overrideSplits.TryGetValue((mesh, table, lightSet), out var split))
                {
                    split = groups.Select(g => (g.Key, new Mesh { Vertices = m.Vertices, Materials = g.Select(k => m.Materials[k]).ToList(), Geometry = m.Geometry },
                        g.Select(k => k < texList.Count ? texList[k] : null).ToList())).ToList();
                    overrideSplits[(mesh, table, lightSet)] = split;
                }
                foreach (var (op, sub, subTex) in split)
                {
                    if (op is { } o) overrideCounts[$"{o} from {pass} (split)"] = overrideCounts.GetValueOrDefault($"{o} from {pass} (split)") + 1;
                    parts.Add(new ModelPart(op is null ? $"0x{mesh:x}" : $"0x{mesh:x}:{op}", sub, transform, subTex, op ?? pass, Sphere: sphere, Pvs: pvs, Reflected: reflected));
                }
                return;
            }
            parts.Add(new ModelPart($"0x{mesh:x}", m, transform, texList, pass, Sphere: sphere, Pvs: pvs, Reflected: reflected));
        }
        warnings.Add($"baked light sets: {litParts} parts");
        warnings.Insert(0, $"{packs.Values.Count(v => v is null)} meshes not decoded, {cache.Values.Count(v => v is not null && v.Materials.Sum(x => x.Triangles.Length) == 0)} with no triangles");
        warnings.Add("named shader parts by pass: " + string.Join(", ", namedPasses.Select(kv => $"{kv.Key}: {kv.Value}")));
        warnings.Add("class-2 template materials by slot (per part): " + string.Join(", ", templateSlots.OrderBy(kv => kv.Key).Select(kv => $"{kv.Key} {kv.Value}")));
        warnings.Add("override passes: " + string.Join(", ", overrideCounts.Select(kv => $"{kv.Key} {kv.Value}")));
        warnings.Add($"colour-table indices: {lightHistogram.Sum()} vertices, {lightHistogram.Take(8).Sum()} in entries 0-7, top: " +
                     string.Join(" ", lightHistogram.Select((c, i) => (c, i)).OrderByDescending(x => x.c).Take(8).Select(x => $"{x.i}:{x.c}")));
        warnings.Add($"{instances} instances, {placements} placements, {packs.Count} meshes, {texturedMaterials} textured / {untexturedMaterials} untextured materials, {bakedLayers} layers baked" +
                     (windowLayersOmitted > 0 ? $", {windowLayersOmitted} window layers omitted (need the second UV set; the engine draws them)" : "") +
                     (pack is null ? " (TEXTURE.DAT .ppf not loaded)" : ""));
        LastCityColours = colourTable;
        // The variant's prop library (resources/prop/<variant>_props.pck: street lamps, poles, trees, benches…), placed
        // as the game does (LoadPropLibrary). Drawn in the default (alpha-tested) pass: the props' own render states
        // are not traced (GU-29).
        string library = $"resources/prop/{Path.GetFileNameWithoutExtension(path)}_props.pck";
        IReadOnlyDictionary<string, Vector2> uvScroll = new Dictionary<string, Vector2>();
        IReadOnlyDictionary<string, IReadOnlyDictionary<int, int>> propStates = new Dictionary<string, IReadOnlyDictionary<int, int>>();
        if (Exists(library))
        {
            var props = LoadPropLibrary(library, colourTable);
            parts.AddRange(props.Parts);
            uvScroll = props.UvScroll;
            cityBillboards.UnionWith(props.Billboards);
            foreach (var (k, v) in props.TextureFrames) cityFrames[k] = v;
            propStates = props.MaterialStates;
            foreach (var (k, v) in props.Tints) tints[k] = v;
            foreach (var (k, v) in props.Layers) layers[k] = v;
            warnings.AddRange(props.Warnings.Where(w => w.Contains("UV")));
            warnings.Add($"props: {props.Parts.Count} from {library}");
        }
        var bounds = Enumerable.Range(0, 6).Select(k => BitConverter.ToSingle(data, 0x80 + 0x238 + 4 * k)).ToArray();
        return new Model($"{path}:city", new TypeFile { Shaders = [], Lods = [] }, "high", parts, warnings)
        {
            Layers = layers,
            Tints = tints,
            WaterMaterials = waterKeys,
            // Template 6 `doublesided` draws with `colorwrite rgb` (both passes of doublesided.shadert), so the frame
            // alpha under it stays (glow.md); exported as its state 9 for the engine (`Batch::rgb_only`).
            // `city_specular` likewise (both passes `colorwrite rgb`, city_specular.shadert's PS2 block).
            MaterialStates = templateKeys.Where(kv => kv.Value == 6).Select(kv => kv.Key)
                .Concat(layers.Where(kv => kv.Value.Kind == CityShaderKind.Specular).Select(kv => kv.Key)).Distinct()
                .ToDictionary(k => k, k => (IReadOnlyDictionary<int, int>)new Dictionary<int, int> { [9] = 7 })
                .Concat(propStates).ToDictionary(),
            UvScroll = uvScroll.Concat(cityScroll).ToDictionary(),
            Billboards = cityBillboards,
            TextureFrames = cityFrames,
            CityBounds = bounds.All(float.IsFinite) && bounds[0] < bounds[3] && bounds[2] < bounds[5] ? bounds : null,
        };
    }

    /// <summary>
    /// The streamed texture pack for a city variant: always <c>&lt;city&gt;_midnight_&lt;weather&gt;.ppf</c>.
    /// Level_Load (0x1A8E70) formats <c>$/resources/city/%s_midnight_%s</c> from the city and weather only and opens
    /// it as stream pack 123 (FUN_0042E8D8 → FUN_0042CC80, extension <c>ppf</c>); stream references always name pack
    /// 123. The dawn/dusk files are never streamed (most are stubs; Tokyo's 5.9 MB ones hold only a subset, and using
    /// them left 3,071 Tokyo dusk materials untextured). The exact file is the fallback only without a midnight pack.
    /// </summary>
    public static ArchiveEntry? CityTexturePack(IGameArchive textures, string cityPath)
    {
        ArchiveEntry? Find(string name) => textures.Entries.FirstOrDefault(e => e.Name.Equals(name, StringComparison.OrdinalIgnoreCase));
        string exact = Path.ChangeExtension(cityPath, ".ppf").Replace('\\', '/');
        var m = System.Text.RegularExpressions.Regex.Match(exact, @"^(.*/[a-z]+)_(dawn|dusk|midnight)_([a-z]+)\.ppf$", System.Text.RegularExpressions.RegexOptions.IgnoreCase);
        if (m.Success && Find($"{m.Groups[1].Value}_midnight_{m.Groups[3].Value}.ppf") is { } midnight) return midnight;
        return Find(exact) is { } e && e.Size >= 0x1000 ? e : null;
    }

    private readonly Dictionary<string, PpfPack> _ppf = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>A pf05 pack from the main archive, cached.</summary>
    public PpfPack Ppf(string path)
    {
        lock (_ppf)
        {
            if (!_ppf.TryGetValue(path, out var p)) _ppf[path] = p = new PpfPack(ReadFile(path));
            return p;
        }
    }

    /// <summary>Slot-mesh model paths ("resources/vehicle/tire.ppf#12") for packs that contain meshes.</summary>
    public IEnumerable<string> SlotMeshPaths(string ppfPath)
    {
        var pack = Ppf(ppfPath);
        for (int s = 0; s < pack.Slots.Count; s++)
            if (pack.Meshes(s).Count > 0) yield return $"{ppfPath}#{s}";
    }

    /// <summary>
    /// Loads the highest-detail mesh in a pf05 slot (e.g. a tyre), textured with the slot's first texture.
    /// Material-to-texture mapping inside slots is not decoded yet; most slots have one main texture.
    /// </summary>
    public Model LoadSlot(string ppfPath, int slot)
    {
        var pack = Ppf(ppfPath);
        var meshes = pack.Meshes(slot);
        var warnings = new List<string>();
        var parts = new List<ModelPart>();
        if (meshes.Count == 0) warnings.Add("Slot has no meshes.");
        else
        {
            var mesh = meshes.Select(m => m.Mesh.ToMesh()).MaxBy(m => m.Vertices.Count)!;
            string? texKey = null;
            if (pack.Textures(slot).FirstOrDefault() is { } tex)
            {
                texKey = $"{ppfPath}#{slot}@{tex.ObjectOffset:x}";
                _slotTextures[texKey] = new Texture
                {
                    Width = tex.Tex0.Width, Height = tex.Tex0.Height, Format = TexFormat.PA8, Flags = 0, Flags2 = 0,
                    Palette = [], Mips = [], Rgba = pack.DecodeRgba(tex),
                };
            }
            parts.Add(new ModelPart($"{ppfPath}#{slot}", mesh, Matrix4x4.Identity, mesh.Materials.Select(_ => texKey).ToList()));
        }
        return new Model($"{ppfPath}#{slot}", new TypeFile { Shaders = [], Lods = [] }, "high", parts, warnings);
    }

    private readonly Dictionary<string, Texture> _slotTextures = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>
    /// The car's stock rim from rim.ppf: the slot whose texture names mention the car (e.g. "whld_rm_cobalt_05_M"
    /// for vp_d_cobalt_05). Falls back to slot 1 (a generic rim). The real default is in the car definition; not decoded.
    /// </summary>
    /// <summary>A rim by the config's RimMdlIdx: the n-th rim.ppf slot that has meshes (empty slots are skipped).</summary>
    private int? RimSlot(int model)
    {
        if (!Exists(RimPath)) return null;
        var pack = Ppf(RimPath);
        for (int s = 0, n = 0; s < pack.Slots.Count; s++)
            if (pack.Meshes(s).Count > 0 && n++ == model) return s;
        return null;
    }

    private const string RimPath = "resources/vehicle/rim.ppf";
    /// <summary>The looks exported per rim: the level-0 mesh and the level-1 mesh in its three spin-blur textures.</summary>
    private const int RimLooks = 4;
    private static string RimSuffix(int look, int matrix) => (look == 0 ? "" : $"@look{look}") + (matrix == 1 ? "@spinner" : "");

    /// <summary>
    /// A vehicle-pack slot's bytes with the slot's load address (+ 0x80) written over its first word, so that
    /// <see cref="CarDefinition"/>'s readers, which rebase pointers on a car pack's leading word, read the slot's objects
    /// (its shader table, instances and bindings, tag delta +0x1308).
    /// </summary>
    /// <summary>
    /// A `rim.ppf` slot's sub-meshes on one level (slot offset of each mesh header, matrix index): the slot's lodgroup (tag
    /// 0x7A9420 in the slot's tag set, + 0x1308) L+4 · level → the level's mesh list { u16, u16 count, vtable, ptr headers };
    /// the lodgroup draw FUN_002A7EF8 loads each sub-mesh's matrix from its header byte +6 (0 the wheel matrix, 1 the
    /// spinner insert's). Null when the slot has no lodgroup.
    /// </summary>
    public static HashSet<(int Header, int Matrix)>? SlotLevel(PpfPack pack, int slot, int level)
    {
        if (pack.SlotBase(slot) is not { } b) return null;
        var s = pack.Slot(slot).ToArray();
        int Off(int at) => at >= 0 && at + 4 <= s.Length ? (int)(BinaryPrimitives.ReadUInt32LittleEndian(s.AsSpan(at)) - b) : -1;
        for (int o = 0; o + 0x14 <= s.Length; o += 4)
        {
            if (BinaryPrimitives.ReadUInt32LittleEndian(s.AsSpan(o)) != 0x7A9420 + 0x1308) continue;
            int list = Off(o + 0x10 + 4 * level);
            if (list < 0 || list + 0xC > s.Length) return null;
            int count = BinaryPrimitives.ReadUInt16LittleEndian(s.AsSpan(list + 2)), headers = Off(list + 8);
            var result = new HashSet<(int, int)>();
            for (int k = 0; k < count && headers >= 0; k++)
                if (Off(headers + 4 * k) is int h and >= 0 && h + 8 <= s.Length) result.Add((h, s[h + 6]));
            return result;
        }
        return null;
    }

    /// <summary>Concatenates meshes (vertices appended, triangle indices offset).</summary>
    public static Mesh MergeMeshes(IReadOnlyList<Mesh> meshes)
    {
        if (meshes.Count == 1) return meshes[0];
        var vertices = new List<MeshVertex>();
        var materials = new List<MeshMaterial>();
        foreach (var m in meshes)
        {
            int start = vertices.Count;
            vertices.AddRange(m.Vertices);
            materials.AddRange(m.Materials.Select(mat => mat with { Triangles = mat.Triangles.Select(i => i + start).ToArray() }));
        }
        return new Mesh { Vertices = vertices, Materials = materials };
    }

    public static byte[]? RebasedSlot(PpfPack pack, int slot)
    {
        if (pack.SlotBase(slot) is not { } b) return null;
        var s = pack.Slot(slot).ToArray();
        if (s.Length < 0x100) return null;
        BitConverter.GetBytes(b + 0x80).CopyTo(s, 0);
        return s;
    }

    /// <summary>The `brakes` list entry's model (customwheels.txt; like the rims, the index among brake.ppf's non-empty
    /// slots: cars 0..3 = slots 1 / 3 / 5 / 7).</summary>
    /// <summary>The brake discs of `default.mccarcustom` (FUN_002CB588: the vehicle's +0x12F4..+0x12FC), front then rear;
    /// the constructor's values (0x2C5894: every disc, 10 inches) without the file.</summary>
    public sealed record BikeRotors(bool[] Left, bool[] Right, float[] Size)
    {
        public static BikeRotors Read(ModelLoader loader, string carName)
        {
            string path = $"tune/vehicle/customdata/{carName}/default.mccarcustom";
            return Parse(loader.Exists(path) ? System.Text.Encoding.Latin1.GetString(loader.ReadFile(path)) : "");
        }

        public static BikeRotors Parse(string text)
        {
            var words = text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
            float Value(string name, float fallback) => Array.IndexOf(words, name) is >= 0 and var i && i + 1 < words.Length
                && float.TryParse(words[i + 1], System.Globalization.CultureInfo.InvariantCulture, out float v) ? v : fallback;
            return new(
                [Value("m_hasLeftBrakeRotors_0", 1) != 0, Value("m_hasLeftBrakeRotors_1", 1) != 0],
                [Value("m_hasRightBrakeRotors_0", 1) != 0, Value("m_hasRightBrakeRotors_1", 1) != 0],
                [Value("m_brakeRotorSizes_0", 10), Value("m_brakeRotorSizes_1", 10)]);
        }
    }

    private const string BrakePath = "resources/vehicle/brake.ppf";
    private const string ExhaustPath = "resources/vehicle/exhaust.ppf";
    /// <summary>The novelty heads' pack (FUN_002CADB0's pack 7) and their slots: 17 + DAT_00619D68 (cheats.md).</summary>
    private const string HeadPath = "resources/vehicle/shared_tex.ppf";
    public const int FirstHeadSlot = 17, Heads = 4;

    private (int Slot, ModelPart Part)? LoadBrake(int model)
    {
        if (!Exists(BrakePath) || model < 0) return null;
        var pack = Ppf(BrakePath);
        for (int s = 0, n = 0; s < pack.Slots.Count; s++)
            if (pack.Meshes(s).Count > 0 && n++ == model) return LoadSlot(BrakePath, s).Parts.FirstOrDefault() is { } part ? (s, part) : null;
        return null;
    }

    public static (Vector3 Min, Vector3 Max) Bounds(Mesh mesh) =>
        mesh.Vertices.Aggregate((Min: new Vector3(float.MaxValue), Max: new Vector3(float.MinValue)),
            (acc, v) => (Vector3.Min(acc.Min, v.Position), Vector3.Max(acc.Max, v.Position)));

    private int? StockRimSlot(string carName)
    {
        const string rimPath = RimPath;
        if (!Exists(rimPath)) return null;
        var pack = Ppf(rimPath);
        string key = carName.StartsWith("vp_d_", StringComparison.OrdinalIgnoreCase) ? carName[5..]
                   : carName.StartsWith("vp_", StringComparison.OrdinalIgnoreCase) ? carName[3..] : carName;
        int slot = 1;
        for (int s = 0; s < pack.Slots.Count; s++)
            if (pack.Textures(s).Any(t => t.Name?.Contains(key, StringComparison.OrdinalIgnoreCase) == true) && pack.Meshes(s).Count > 0)
            { slot = s; break; }
        return slot;
    }

    /// <summary>Loads one compiled part from a car package (untextured until the car's shader list is decoded).</summary>
    public Model LoadPart(string packagePath, string partName)
    {
        var pkg = Package(packagePath);
        int at = partName.IndexOf('@');
        string file = at < 0 ? partName : partName[..at];
        var entry = pkg.Entries.First(e => e.Name.Equals(file, StringComparison.OrdinalIgnoreCase));
        var data = pkg.Read(entry);
        var mesh = (at < 0 ? PckMesh.Read(data) : PckMesh.ReadAt(data, Convert.ToInt32(partName[(at + 1)..], 16))).ToMesh();
        var part = new ModelPart(partName, mesh, Matrix4x4.Identity, mesh.Materials.Select(_ => (string?)null).ToList());
        var type = new TypeFile { Shaders = [], Lods = [] };
        return new Model($"{packagePath}:{partName}", type, "high", [part], []);
    }

    /// <summary>Finds a texture by name: the model's texture/ folder, then shared folders, then anywhere.</summary>
    public string? ResolveTexture(string modelDir, string name, List<string>? warnings = null)
    {
        foreach (var candidate in new[] { modelDir + "texture/" + name, modelDir + name, "texture/" + name })
            if (Exists(candidate)) return candidate;

        var matches = _byFileName[name].ToList();
        if (matches.Count > 0)
        {
            // Prefer the match sharing the longest directory prefix with the model.
            return matches.MaxBy(e => CommonPrefix(e.Name, modelDir))!.Name;
        }
        warnings?.Add($"Missing texture {name}");
        return null;
    }

    public Texture? LoadTexture(string? path) =>
        path is null ? null
        : _slotTextures.TryGetValue(path, out var slotTex) ? slotTex
        : Exists(path) ? Texture.Read(ReadFile(path)) : null;

    private static string DirectoryOf(string path)
    {
        int slash = path.LastIndexOf('/');
        return slash < 0 ? "" : path[..(slash + 1)];
    }

    private static int CommonPrefix(string a, string b)
    {
        int n = 0;
        while (n < a.Length && n < b.Length && char.ToLowerInvariant(a[n]) == char.ToLowerInvariant(b[n])) n++;
        return n;
    }
}

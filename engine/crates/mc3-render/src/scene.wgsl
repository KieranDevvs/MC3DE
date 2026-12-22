// MC3DE scene shader. Reproduces the PS2 city material passes in one pass (both UV sets are available here):
//   simple : base
//   window : base + layer(uv1) * tint * base.a        city_window.shadert, pass 2 blend "destalpha one"
//   detail : base * (1 - layer(uv0 * scale).a)       city_road.shadert, pass 2 normal blend, layer RGB = 0
//   specular: base * tint.rgb + layer(reflect uv) * As  city_specular.shadert, pass 2 "ps2blend Cs 0 As Cd", no fog
// Vertex colours use the PS2 scale (1.0 = neutral), as does texture modulation.

// Per-frame values. Fog follows the city variant's .parfileio (fog_color, fog_start, fog_end, fog_clamp).
struct Camera {
    view_proj: mat4x4<f32>,
    sky_view_proj: mat4x4<f32>,  // view without translation: the sky hat follows the camera
    camera_pos: vec4<f32>,       // w = the sky hat's base colour factor (FUN_0025C1E8: 127 / 255 when rainy, else 1)
    fog_color: vec4<f32>,        // w = the sky hat's constant alpha (FUN_0025C1E8's colour: main view 0.5, mirrored 1)
    fog: vec4<f32>,              // start, end, max amount, enabled (0/1)
    color_filter: vec4<f32>,     // mcColorFilter RGB 0..1, alpha = GS As/128 (0 = off)
    time: vec4<f32>,             // x = game clock in seconds (DAT_0070E524), y = −K of the PS2 look's mips (0: off), z = the view drew
                                 // the environment map (in the map's own pass: z = backdrop scroll, w = intensity)
    view: vec4<f32>,             // x = the rider reflection scale's field-of-view factor (rider::fov_factor),
                                 // y = 1 when the HUD arrow's full ambient lights the parked car (GU-182),
                                 // zw = the view's size in pixels (the AA1 edge draw, vs_aa1_edge)
    picture: vec4<f32>,          // x = 1 / the picture's share of the frame's height (the garage's letterbox); with DLSS
                                 // (else 0) yz = the frame's jitter in clip units, w = the textures' level bias
    car_rig: array<vec4<f32>, 8>, // the car light rig: 0..2 directions, 3..5 colours, 6 ambient, 7.x = set
    car_dent: array<vec4<f32>, 64>, // 16 cars' 16 damage zone scales (VU mem 792..807 .w), four vec4 per car
    object_rigs: array<vec4<f32>, 1024>, // 128 objects' own rigs in car_rig's rows (instance rig k > 0: entry k − 1)
};

struct MaterialParams {
    base_color: vec4<f32>,
    tint: vec4<f32>,
    scale: vec2<f32>,
    kind: u32,       // 0 simple, 1 window, 2 detail, 3 water, 4 specular, 5 carpaint + vinyl
    flags: u32,      // bit 0: has base texture
    alpha_ref: f32,  // GS alpha test reference (ATST GREATER), 0..1 where 1.0 = PS2 alpha 0x80
    mask_alpha: f32, // flags bit 14: non-zero = pass 1's vertex alpha factor C of 0x80, (At · C) >> 7 (`sprocket`, GU-127)
    uv_scroll: vec2<f32>,  // light cards: uv0 += fract(uv_scroll * time) (texture matrix, FUN_002AF440)
    slide: vec2<f32>,      // flags bit 4 (texture matrix): uv = scale * uv0 + fract(uv_scroll * time + slide)
    glow: vec2<f32>,       // .x: flags bit 22's pass 3 alpha (`brakeTemp`)
    texgen: vec4<f32>,     // flags bit 5 (rig): mem 53.x, texture-matrix scale, slide, ambient lift (GU-12)
};

@group(0) @binding(0) var<uniform> camera: Camera;
// The car environment map `__envmap__` (vu1.md "The environment map"): clamped, bilinear, level 0 (FUN_002B9070).
@group(0) @binding(1) var env_tex: texture_2d<f32>;
@group(0) @binding(2) var env_sampler: sampler;
// `__specular__`, the map's 64 × 64 copy (FUN_003B53A8): repeating (`tex_sampler`).
@group(0) @binding(3) var specular_tex: texture_2d<f32>;

@group(1) @binding(0) var<uniform> material: MaterialParams;
@group(1) @binding(1) var base_tex: texture_2d<f32>;
@group(1) @binding(2) var layer_tex: texture_2d<f32>;
@group(1) @binding(3) var tex_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) uv0: vec2<f32>,
    @location(4) uv1: vec2<f32>,
    @location(5) m0: vec4<f32>,
    @location(6) m1: vec4<f32>,
    @location(7) m2: vec4<f32>,
    @location(8) m3: vec4<f32>,
    @location(9) tint: vec4<f32>,
    @location(10) dent: vec4<f32>,  // carpaint only: dent vector − 127.5, zone + 1 (0 = none)
    @location(11) dented: f32,      // per instance: the car's dent table + 1 (0 = none)
    @location(12) rig: f32,         // per instance: 0 the frame's car rig, k the object rig k − 1 (R-13)
    @location(13) fade: vec4<f32>,  // per instance: the props' distance fade in each view (camera.time.w)
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) uv1: vec2<f32>,
    @location(3) normal: vec3<f32>,
    @location(4) fog: f32,
    @location(5) reflect_uv: vec2<f32>,
    // carpaint_3pass_dc texgen inputs (vu1.md program 13): the vertex's clip x, y (not divided by w) and its
    // normal through the clip matrix (x, y, w), x and y in the PS2's guard-banded clip space (GU-180, scene_vertex).
    @location(6) clip_xy: vec2<f32>,
    @location(7) clip_n: vec3<f32>,
    // `lighting dir` (vu1.md "Lighting"): Σ max(0, −d_k · n) · colour_k + ambient per vertex, clamped ≤ 1 where used
    // (after a material's ambient lift, `rig_lit`).
    @location(8) rig_color: vec3<f32>,
    // clip w (the view depth): the GS's Q = 1 / w for the PS2 look's mip level.
    @location(9) depth: f32,
    // carpaint_3pass_dc's per-vertex Fresnel term (+44.w): clamp((n_c.w + 1) · FresnelScale, FresnelMin, FresnelMax)
    // (`addz.w`, `mulw.w`, `maxy.w`, `miniz.w`), × the mem 792 entry's `.z` (1 from every car's FUN_002FD2E8).
    // GU-126: the GS interpolates RGBAQ affinely in screen space (its vertices are screen positions; only STQ carries
    // Q), so this vertex alpha is `linear`, not perspective-correct.
    @location(10) @interpolate(linear) fresnel: f32,
    // The instance's rig ambient (rgb) and w = 1 when that rig is set (the car rig or the object's own).
    @location(11) rig_ambient: vec4<f32>,
    // Unexpanded corners and pixel centre local to this viewport, including split views.
    @location(12) @interpolate(flat) edge_ab: vec4<f32>,
    @location(13) @interpolate(flat) edge_cd: vec4<f32>,
    @location(14) edge_pixel: vec3<f32>,
};

// The unfogged part of the colour (specular's reflection pass has fogblend 0); `fogged` adds it after the fog.
var<private> unfogged_add: vec3<f32>;
// The destination alpha the GS leaves after the material's last pass that writes A (GU-128; glow.md "Frame alpha"):
// the GS writes that pass's As unblended (ALPHA_1 blends RGB only; FBA_1 is never set, so no 0x80 is ORed in), and
// a pass whose alpha test fails with AFAIL KEEP / RGB_ONLY, or whose colour mask lacks A, leaves the alpha below it
// (`gs_keep`). `shade` sets both; by default the value is the shaded alpha. Read by `fs_frame_alpha` (the batch's
// alpha-only draw, `Batch::frame_alpha`) and by the unblended entries (`fs_opaque`, `fs_type_cutout`, `fs_type_source`).
var<private> gs_alpha: f32;
var<private> gs_keep: bool;
var<private> gs_set: bool;
// `default_shiny(_rim)`'s pass 2 (GU-127): pass 1's clamped colour and the map's term `ps2blend Cs 0 Ad Cd` adds by
// pass 1's alpha. The GEQUAL entries (premultiplied blend) fog each pass's colour and add both before the single
// clamp, as the GS does (`envmap::shiny_add_premultiplied`); other entries take the folded colour.
var<private> shiny_c1: vec3<f32>;
var<private> shiny_term: vec3<f32>;
var<private> shiny_set: bool;

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    return scene_vertex(v);
}

// GU-126 / GU-127: the GS's AA1 edge pass for `aa_trim`, `aa_chrome` and `more_chrome_wheel_hi_lod_aa` (their draws
// set PRMODE AA1 through FUN_002AD160(1, 1, 0, 0)). PCSX2, the agreed reference, rasterises the triangle's interior
// as usual (alpha 0x80 there, so the ALPHA blend (Cs − Cd)·As + Cd leaves Cs) and then steps along each edge, drawing
// the pixel the edge crosses on each row (column, for an x-major edge) with alpha = the pixel's covered fraction
// along the minor axis, blended by the ALPHA register and without z write. Each triangle's expanded
// draw follows its own interior. Coverage is evaluated at pixel centres on the original three edges.
fn edge_cross(a: vec2<f32>, b: vec2<f32>) -> f32 {
    return a.x * b.y - a.y * b.x;
}

// Clip coverage coordinates before dividing by w. The GPU clips the expanded
// shading triangle separately, so it retains its normal depth and UV interpolation.
struct EdgePolygon {
    point: array<vec2<f32>, 4>,
    count: u32,
}

fn edge_polygon(c: array<vec4<f32>, 3>, scale: vec2<f32>) -> EdgePolygon {
    var poly: EdgePolygon;
    for (var i = 0u; i < 3u; i++) {
        let a = c[i];
        let b = c[(i + 1u) % 3u];
        if (a.z >= 0.0 && a.w > 0.0) {
            poly.point[poly.count] = a.xy / a.w * scale;
            poly.count++;
        }
        // Strict sign change avoids duplicating a corner exactly on z = 0.
        if ((a.z < 0.0 && b.z > 0.0) || (a.z > 0.0 && b.z < 0.0)) {
            let hit = mix(a, b, a.z / (a.z - b.z));
            if (hit.w > 0.0) {
                poly.point[poly.count] = hit.xy / hit.w * scale;
                poly.count++;
            }
        }
    }
    if (poly.count == 3u) { poly.point[3] = poly.point[2]; }
    return poly;
}

// Intersect the two one-pixel offset lines. At sharp tips 1 + dot
// loses precision and a length cap cuts into the sampled edge.
fn edge_miter(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let d = dot(a, b);
    if (d >= 0.0) { return -(a + b) / (1.0 + d); }
    let det = a.x * b.y - a.y * b.x;
    if (det == 0.0) { return vec2<f32>(0.0); }
    return vec2<f32>(a.y - b.y, b.x - a.x) / det;
}

@vertex
fn vs_aa1_edge(v: VertexIn, @location(14) next: vec3<f32>, @location(15) prev: vec3<f32>, @builtin(vertex_index) index: u32) -> VertexOut {
    var out = scene_vertex(v);
    let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    let k = index % 3u;
    // The corners in triangle order (this vertex is corner k). Only carpaint morphs, so the other two need no dent.
    var c: array<vec4<f32>, 3>;
    c[k] = out.clip;
    c[(k + 1u) % 3u] = camera.view_proj * model * vec4<f32>(next, 1.0);
    c[(k + 2u) % 3u] = camera.view_proj * model * vec4<f32>(prev, 1.0);
    let size = camera.view.zw;
    // Pixels, y down (the frame's rows).
    let to_px = vec2<f32>(0.5, -0.5) * size;
    let poly = edge_polygon(c, to_px);
    let s = poly.point;
    let area = edge_cross(s[1] - s[0], s[2] - s[0]) + edge_cross(s[2] - s[0], s[3] - s[0]);
    if (poly.count < 3u || abs(area) < 1e-4 || any(size < vec2<f32>(1.0))) {
        out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let sigma = sign(area);
    // Projected directions in homogeneous form. This preserves their orientation
    // across w = 0, including when the original corner lies on the eye plane.
    let p = c[k];
    let before = c[(k + 2u) % 3u];
    let after = c[(k + 1u) % 3u];
    let d_in = (p.xy * before.w - before.xy * p.w) * to_px;
    let d_out = (after.xy * p.w - p.xy * after.w) * to_px;
    let n1 = sigma * normalize(vec2<f32>(-d_in.y, d_in.x));
    let n2 = sigma * normalize(vec2<f32>(-d_out.y, d_out.x));
    let o = edge_miter(n1, n2);
    out.clip = vec4<f32>(out.clip.xy + o / to_px * out.clip.w, out.clip.zw);
    // GS integer sample centres vs wgpu half-integers. Use local coordinates so a
    // split viewport does not need its framebuffer origin in the camera uniform.
    let origin = 0.5 * (size - vec2<f32>(1.0));
    out.edge_ab = round((vec4<f32>(s[0], s[1]) + origin.xyxy) * 16.0) / 16.0;
    out.edge_cd = round((vec4<f32>(s[2], s[3]) + origin.xyxy) * 16.0) / 16.0;
    out.edge_pixel = vec3<f32>(out.clip.xy * to_px + origin * out.clip.w, out.clip.w);
    return out;
}

// GU-127: evaluate the major-axis step directly at this pixel. The signed cross product
// divided by the major span is the distance on the dependent axis. Only one edge can
// own a pixel: the other two half-plane tests must pass (PCSX2 DrawEdgeTriangle).
fn aa1_sample(a: vec2<f32>, b: vec2<f32>, c: vec2<f32>, last: vec2<f32>, p: vec2<f32>) -> f32 {
    let winding = sign(edge_cross(b - a, c - a) + edge_cross(c - a, last - a));
    if (winding == 0.0) { return 0.0; }
    var corners = array<vec2<f32>, 4>(a, b, c, last);
    var coverage = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let u = corners[i];
        let v = corners[(i + 1u) % 4u];
        if (all(u == v)) { continue; }
        let d = (v - u) * winding;
        let side = edge_cross(d, p - u);
        let top_left = d.y < 0.0 || (d.y == 0.0 && d.x > 0.0);
        if (side > 0.0 || (side == 0.0 && top_left)) { continue; }
        let span = max(abs(d.x), abs(d.y));
        if (coverage > 0.0 || side <= -span) { return 0.0; }
        let lo = min(u, v);
        let hi = max(u, v);
        if (p.x < floor(lo.x) || p.x > ceil(hi.x) ||
            p.y < ceil(lo.y - 1.0) || p.y > floor(hi.y + 1.0)) { return 0.0; }
        coverage = (span + side) / span;
    }
    // The software GS keeps the upper seven bits of the unsigned 16-bit coverage.
    return floor(coverage * (65535.0 / 512.0)) / 128.0;
}

fn aa1_coverage(in: VertexOut) -> f32 {
    return aa1_sample(in.edge_ab.xy, in.edge_ab.zw, in.edge_cd.xy, in.edge_cd.zw, round(in.edge_pixel.xy / in.edge_pixel.z));
}

// The edge pixels of an AA1 class with alpha test ALWAYS (`more_chrome_wheel_hi_lod_aa`): the colour the interior
// draws, with its alpha replaced by the coverage (normal blend, colour only: `colorwrite rgb`).
@fragment
fn fs_aa1_edge(in: VertexOut) -> @location(0) vec4<f32> {
    let cov = aa1_coverage(in);
    if (cov <= 0.0) {
        discard;
    }
    return vec4<f32>(fogged(in, shade(in)).rgb, cov);
}

// As `fs_aa1_edge` under the defaults' NOTEQUAL 0 (`aa_trim`, `aa_chrome`, Pass::TypeSource): the test runs on the
// fragment's own alpha before the coverage replaces it.
@fragment
fn fs_aa1_edge_source(in: VertexOut) -> @location(0) vec4<f32> {
    let cov = aa1_coverage(in);
    let c = shade(in);
    if (cov <= 0.0 || c.a <= 0.0) {
        discard;
    }
    return vec4<f32>(fogged(in, c).rgb, cov);
}

// City props (FUN_0038C520): the mesh fade is the base colour's alpha, which a material with a `basecolor` of its own
// (the cards' tint) replaces.
@vertex
fn vs_prop(v: VertexIn) -> VertexOut {
    var out = scene_vertex(v);
    if (all(material.base_color == vec4<f32>(1.0))) {
        out.color.a *= v.fade[u32(camera.time.w)];
    }
    return out;
}

// Props in pass 0x20 (no lod flags): FUN_0038BE98 branches (0x38C01C) to pass 8's set-up 0x38C2A4: raw ALPHA 0x01 =
// (Cd − Cs)·As + Cs, ATST ALWAYS. The base alpha is inverted, so an unfaded prop has As 0 and is opaque.
@vertex
fn vs_prop_default(v: VertexIn) -> VertexOut {
    var out = scene_vertex(v);
    out.color.a *= 1.0 - v.fade[u32(camera.time.w)];
    return out;
}

// Row j of rig r (0: the frame's car rig, k > 0: object rig k − 1; car_rig's layout).
fn rig_row(r: u32, j: u32) -> vec4<f32> {
    if (r == 0u || 128u < r) {
        return camera.car_rig[j];
    }
    return camera.object_rigs[(r - 1u) * 8u + j];
}

// The PS2 clip matrix's ×4 guard band (camera +0x198, FUN_0052E1C0; vu1.md "The guard band", GU-180).
const GUARD_BAND: f32 = 0.25;

// The light, smoke, fire and fountain cards (class 0x13's draw FUN_005971C0; `MaterialParams._pad[3]` = -1): the instance
// keeps its y axis and place, x = the direction to the camera × y, z = x × y, both unit. Every other place mirrors x.
fn card_model(model: mat4x4<f32>) -> mat4x4<f32> {
    let up = model[1].xyz;
    let at = model[3].xyz;
    let to_camera = camera.camera_pos.xyz - at;
    let x = unit_or_zero(cross(unit_or_zero(to_camera), up));
    let z = unit_or_zero(cross(x, up));
    let even = ((i32(at.x * 1269.0) + i32(at.z * 1031.0)) & 1) == 0;
    return mat4x4<f32>(vec4<f32>(select(x, -x, even), 0.0), model[1], vec4<f32>(z, 0.0), model[3]);
}

fn unit_or_zero(v: vec3<f32>) -> vec3<f32> {
    let l = dot(v, v);
    return select(vec3<f32>(0.0), v / sqrt(l), l > 0.0);
}

fn scene_vertex(v: VertexIn) -> VertexOut {
    let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    let card = material.kind == 0u && material.glow.y == -1.0;
    var out: VertexOut;
    // The carpaint morph stage (vu1.md program 13, 0x7C..0x9F): position += (dent − 127.5) × table[zone].w.
    var position = v.position;
    if (v.dent.w > 0.5 && v.dented > 0.5) {
        let zone = u32(v.dent.w - 0.5) & 15u;
        let base = (u32(v.dented - 0.5) & 15u) * 4u;
        position += v.dent.xyz * camera.car_dent[base + zone / 4u][zone % 4u];
    }
    out.clip = camera.view_proj * model * vec4<f32>(position, 1.0);
    // Apart, so that every other vertex keeps its exact position.
    if (card) {
        out.clip = camera.view_proj * card_model(model) * vec4<f32>(position, 1.0);
    }
    out.depth = out.clip.w;
    // The instance colour multiplies the vertex colour, except for the other materials of a model whose `ambient_body`
    // materials take it as their GS base colour (flags bit 9; the traffic paint, FUN_003B8BD8).
    out.color = v.color * select(v.tint, vec4<f32>(1.0), (material.flags & 512u) != 0u);
    // A `.type` pass of VU program 15 (flags bit 2 on kind 0 without bit 3; GU-125): the +128 quad is the bone weights,
    // not a colour, so only the instance colour (the traffic paint for `ambient_body`, else neutral) is kept.
    if ((material.flags & 12u) == 4u && material.kind == 0u) {
        out.color = select(v.tint, vec4<f32>(1.0), (material.flags & 512u) != 0u);
    }
    // `ambient_body` (bit 8): VU program 15 takes no vertex colour; its alpha is the base colour's alone (the shells'
    // vertex alpha is 0 or 1/255).
    if ((material.flags & 256u) != 0u) {
        out.color.a = v.tint.a;
    }
    out.uv0 = v.uv0;
    if (card) {
        // Its scroll clock runs (x + z) · 2.4333334 s ahead (DAT_0070E528).
        out.uv0 += fract(material.uv_scroll * ((v.m3.x + v.m3.z) * 2.4333334));
    }
    out.uv1 = v.uv1;
    out.normal = (model * vec4<f32>(v.normal, 0.0)).xyz;
    // GU-180: the texgen inputs in the PS2's clip space. Every VU1 texgen (programs 6, 7, 9..14, 16, 17) reads clip.xy
    // and the normal's clip xy from mem 20..23 = mem 4..7 × the model, and the camera bind FUN_0052E1C0 uploads mem
    // 4..7 with its x and y × camera +0x198 = 0.25 (the ×4 guard band; mem 8 / 9, the viewport, are four times the
    // screen). No texgen has a constant that undoes it (only `distort_dc`'s (4u, −4v)), and the texture matrix
    // (FUN_002AF440 → FUN_002AE128, mem 16..19) is the scales / slides as built. So clip_xy and clip_n.xy hold a
    // quarter of the port's clip x, y and every texgen below is its program's own formula; clip_n.z (n_c.w, the
    // Fresnel term's) is not scaled.
    let clip_n = camera.view_proj * vec4<f32>(out.normal, 0.0);
    // The garage's letterboxed picture is full height on the PS2 (`Frame::picture`).
    let picture = vec2<f32>(GUARD_BAND, GUARD_BAND * camera.picture.x);
    // DLSS's jitter moves the picture, not what a texgen sees in it.
    out.clip_xy = picture * (out.clip.xy - camera.picture.yz * out.clip.w);
    out.clip_n = vec3<f32>(picture * clip_n.xy, clip_n.w);
    // `texgen reflect` (VU program 14 city_reflect_ci, 0x115..0x166, vu1.md): (u, v) = the vertex's clip x / w, y / w
    // plus the clip-space x, y of its normal (model -> clip without w), through the texture matrix (FUN_002AF440:
    // scales 0.75 with slides set -> no centring, slides 0.5): s = 0.75 u + 0.5, t = 0.75 v + 0.5. Interpolated
    // perspective-correct, as the program writes STQ with Q = 1 / w. Clip y is up in both (GU-37).
    out.reflect_uv = 0.75 * (out.clip_xy / out.clip.w + out.clip_n.xy) + 0.5;
    out.fresnel = clamp((clip_n.w + 1.0) * material.tint.w, material.tint.y, material.tint.z);
    // `car_window` (flags bit 12; VU program 10, vu1.md "specular2_dc"): the same term with mem 53 = (EnvScale,
    // Min / 2, Max / 2, Scale) (texgen holds them unhalved), stored at +44.w and sent by pass 2 as the vertex alpha
    // ftoi0(255 · F) (mem 52.w = 255): in PS2 units (1 = 0x80) floor(255 · F) / 128.
    if ((material.flags & 4096u) != 0u) {
        let p = material.texgen;
        out.fresnel = floor(255.0 * clamp((clip_n.w + 1.0) * p.w, 0.5 * p.y, 0.5 * p.z)) / 128.0;
    }
    // Carbon fibre (flags bit 13; VU program 12, vu1.md "carbon_fiber_dc"): F with the class's constant mem 53 =
    // (0.8, 0.1, 0.8, 1) (FUN_003B86D8), sent by pass 3 as ftoi0(F · mem 42.w), mem 42.w = 0x80 (basecolor 0x80FFFFFF).
    if ((material.flags & 8192u) != 0u) {
        out.fresnel = floor(128.0 * clamp((clip_n.w + 1.0) * 1.0, 0.1, 0.8)) / 128.0;
    }
    // `colored_glass` (flags bit 26; program 7, mem 53 = (0.9, 0.123, 1, 1.5), mem 42.w = 128): ⌊128 · F⌋ / 128.
    if ((material.flags & 67108864u) != 0u) {
        out.fresnel = floor(128.0 * clamp((clip_n.w + 1.0) * 1.5, 0.123, 1.0)) / 128.0;
    }
    // The rider classes (flags bit 27; program 9, vu1.md "`skinned_fresnel`"): the program-9 pass's vertex alpha
    // ftoi0(F · mem 42.w), F with the class's mem 53 (tint), mem 42.w = glow.y; `cloth_detailmap`'s pass 2 (mode 4) is
    // program 1's, mem 42.w alone.
    if ((material.flags & 134217728u) != 0u) {
        out.fresnel = floor(out.fresnel * material.glow.y) / 128.0;
        if (u32(material.texgen.y + 0.5) == 4u) {
            out.fresnel = material.glow.y / 128.0;
        }
    }
    // The emissive lights (flags bit 25; program 10 with mem 53 = (0.8, 0.2, 0.8, 1), mem 52.w = 255): ⌊255 · F⌋ / 128.
    if ((material.flags & 33554432u) != 0u) {
        out.fresnel = floor(255.0 * clamp((clip_n.w + 1.0) * 1.0, 0.2, 0.8)) / 128.0;
    }
    let n = normalize(out.normal + vec3<f32>(0.0, 1e-6, 0.0));
    // The instance's rig: the frame's car rig, or its own (an object drawn with its own FUN_00258750 rig uploaded
    // through the hook DAT_00615D08 before its draw, e.g. a train car, FUN_00213DD0).
    let r = u32(max(v.rig, 0.0) + 0.5);
    var lit = rig_row(r, 6u).rgb;
    // FUN_002ADC28 uploads the light directions as −d_k · r_j / 128 over the model matrix's rows r_j, scale and all,
    // so the dot −d_k · (n · M) grows with the instance's scale (vu1.md "Lighting"): the unit normal through the model
    // matrix, not renormalised. Cars are unscaled; the distance-scaled world icons (FUN_002FF480) saturate (GU-94).
    let n_lit = out.normal;
    for (var k = 0u; k < 3u; k++) {
        lit += max(-dot(rig_row(r, k).xyz, n_lit), 0.0) * rig_row(r, 3u + k).rgb;
    }
    out.rig_color = lit;
    out.rig_ambient = vec4<f32>(rig_row(r, 6u).rgb, rig_row(r, 7u).x);
    // FUN_002AE4F8 / VU: F = clamp((d - end) * 255 / (start - end), (1 - fog_clamp) * 255, 255), fog = 1 - F / 255:
    // linear from start to end, capped at fog_clamp. d is the view depth: the city programs 0 / 14 take each
    // vertex's clip-space w (stored at VU mem 109+, 0x23D) through mem 32 (vu1.md "City fog").
    let depth = out.clip.w;
    out.fog = min(clamp((depth - camera.fog.x) / max(camera.fog.y - camera.fog.x, 1.0), 0.0, 1.0), camera.fog.z) * camera.fog.w;
    return out;
}

// vs_main without fog: draws made with the VU fog bit (draw-state word bit 0x8, FUN_0052EE00) clear.
@vertex
fn vs_unfogged(v: VertexIn) -> VertexOut {
    var out = scene_vertex(v);
    out.fog = 0.0;
    return out;
}

fn sky_vertex(v: VertexIn) -> VertexOut {
    let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    var out: VertexOut;
    out.clip = camera.sky_view_proj * model * vec4<f32>(v.position, 1.0);
    out.depth = out.clip.w;
    out.color = vec4<f32>(v.color.rgb * camera.camera_pos.w, v.color.a * camera.fog_color.w);
    out.uv0 = v.uv0;
    out.uv1 = v.uv1;
    out.normal = v.normal;
    out.fog = 0.0;
    return out;
}

@vertex
fn vs_sky(v: VertexIn) -> VertexOut {
    var out = sky_vertex(v);
    out.clip.z = out.clip.w * 0.99999; // at the far plane: behind everything
    return out;
}

// The sky hat's second mesh in the car environment map (GU-126): FUN_0025C1E8 draws it at the map camera with ZTST
// GEQUAL and no z write after the city objects, from its own geometry's Z (the hat's radius is about 101 m), so it
// covers the objects beyond it. In the main view the sky is drawn first and untested, hence `vs_sky`'s far plane.
@vertex
fn vs_env_sky(v: VertexIn) -> VertexOut {
    return sky_vertex(v);
}

fn fogged(in: VertexOut, c: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(min(mix(c.rgb, camera.fog_color.rgb, in.fog) + unfogged_add, vec3<f32>(1.0)), c.a);
}

// Fragment entry points, one per GS render pass (city passes from FUN_00256268; see mc3_assets::Pass).
// Blending is configured on the pipeline; these choose the alpha test and the alpha output.

// The rider classes' passes in one fragment (flags bit 27; `rider::shade`). Pass 1 (`c1`, `a1`): the texture × pass
// 1's mem 42 (base_color) × min(S, 1) (the vertex colour), alpha the texture's × mem 42.w, written over the frame
// (`ps2blend 0 0 As Cs`). Pass 2 (program 9): texture 2 at the texgen × (min(S, 1) × mem 42 (slide, glow.x)), clamped,
// alpha its texel's × ⌊F · mem 42.w⌋ / 128, blended by texgen.y: 1 normal (0x44), 2 Cs · Ad + Cd (0x58), 3 Cs · 127
// / 128 + Cd (0x68, rgb only), 4 Cd · As + Cd (0x49, `cloth_detailmap`'s program-1 pass at the model UVs × scale about
// the centre, rgb only), 5 a normal blend over a normal-blended pass 1 (`visor_normal`, composited); 0 a single
// program-9 pass, the base at the texgen with alpha × ⌊F · mem 42.w⌋ / 128. The frame alpha is pass 2's As where it
// writes rgba. Pass 2 needs the view's map when it binds `__envmap__` / `__specular__` (bits 30 / 31).
// GU-173: the texgen passes' texture-matrix scale. A negative texgen.y is −lod for a class draw that rescales the
// layer each frame (FUN_003B5F50): lod · (0.35 + 0.65 · (fov − 25) / 40), the factor in camera.view.x.
fn texgen_scale() -> f32 {
    if (material.texgen.y < 0.0) {
        return -material.texgen.y * camera.view.x;
    }
    return material.texgen.y;
}

// GS MODULATE: interpolate the VU alpha in screen space, truncate to a byte,
// then multiply by the sampled alpha. The RGB blend still uses its own factor.
fn rider_alpha(texel: f32, vertex: f32) -> f32 {
    return floor(floor(texel * 128.0 + 0.5) * floor(vertex * 128.0) / 128.0) / 128.0;
}

fn rider_fold(in: VertexOut, uv: vec2<f32>, c1: vec3<f32>, a1: f32, base_a: f32) -> vec4<f32> {
    let mode = u32(material.texgen.y + 0.5);
    // Hair (3) and cloth detail (4) mask A on pass 2. Without a reflection
    // the first pass also survives. Single-pass chrome uses program 9 directly.
    gs_set = true;
    gs_alpha = rider_alpha(base_a, material.base_color.a * in.color.a);
    if (mode == 0u) {
        gs_alpha = rider_alpha(base_a, in.fresnel);
        return vec4<f32>(c1, base_a * in.fresnel);
    }
    var t2 = gs_sample(layer_tex, uv, in.depth);
    if (mode == 4u) {
        t2 = gs_sample(layer_tex, in.uv0 * material.scale + 0.5 - 0.5 * material.scale, in.depth);
    }
    if ((material.flags & 1073741824u) != 0u) {
        if (camera.time.z < 0.5) {
            return vec4<f32>(c1, a1);
        }
        t2 = textureSampleLevel(env_tex, env_sampler, uv, 0.0);
    }
    if ((material.flags & 2147483648u) != 0u) {
        if (camera.time.z < 0.5) {
            return vec4<f32>(c1, a1);
        }
        t2 = textureSampleLevel(specular_tex, tex_sampler, uv, 0.0);
    }
    let p2 = vec3<f32>(material.slide, material.glow.x);
    let cp = min(t2.rgb * p2 * in.color.rgb, vec3<f32>(1.0));
    let ap = t2.a * in.fresnel;
    if (mode != 3u && mode != 4u) {
        gs_alpha = rider_alpha(t2.a, in.fresnel);
    }
    switch mode {
        case 1u: {
            return vec4<f32>(c1 + (cp - c1) * ap, ap);
        }
        case 2u: {
            return vec4<f32>(c1 + cp * a1, ap);
        }
        case 3u: {
            return vec4<f32>(c1 + cp * (127.0 / 128.0), a1);
        }
        case 4u: {
            return vec4<f32>(c1 + c1 * ap, a1);
        }
        default: {
            let a = clamp(a1, 0.0, 1.0);
            let b = clamp(ap, 0.0, 1.0);
            // rider_visor_normal: the combined opacity is only the RGB blend factor.
            // Pass 2 overwrites destination alpha with its own GS-modulated byte.
            let total = 1.0 - (1.0 - a) * (1.0 - b);
            return vec4<f32>((c1 * a * (1.0 - b) + cp * b) / max(total, 1e-4), total);
        }
    }
}

@fragment
fn fs_opaque(in: VertexOut) -> @location(0) vec4<f32> {
    // Pass 0x2: ALPHA = Cs (or ABE off), alpha test ALWAYS. The frame alpha is As (colour mask 0xF; glow.md "Frame
    // alpha"): the sky hat's texture alpha, the city's texel × vertex alpha.
    let c = shade(in);
    return fogged(in, vec4<f32>(c.rgb, frame_alpha(in, gs_alpha)));
}

// The alpha-only draw after a folded multi-pass material's colour (`Batch::frame_alpha`, pipeline `frame_alpha`: colour
// mask A, no blend, no depth write, LEQUAL against the colour draw's depth): the GS's per-pass destination alpha
// (`gs_alpha`), or nothing where its last alpha-writing pass leaves the frame's (`gs_keep`).
@fragment
fn fs_frame_alpha(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (gs_keep) {
        discard;
    }
    return vec4<f32>(c.rgb, clamp(gs_alpha, 0.0, 1.0));
}

// The frame alpha a two-pass city material leaves (glow.md "Frame alpha"): `city_window` pass 1 writes the base
// texture's As (alphablend off, the slot's colour mask 0xF) and pass 2 is `colorwrite rgb`; `city_road` pass 2 (the
// detail grain, no colorwrite of its own) writes the grain's As. Other kinds: the shaded alpha.
fn frame_alpha(in: VertexOut, a: f32) -> f32 {
    // ped.shadert. Rider materials (bit 27) use bit 31 for a specular texture instead.
    if ((material.flags & 0x88000000u) == 0x80000000u) {
        return 0.0;
    }
    if (material.kind == 1u) {
        return clamp(gs_sample(base_tex, in.uv0, in.depth).a * in.color.a, 0.0, 1.0);
    }
    if (material.kind == 2u) {
        return clamp(gs_sample(layer_tex, in.uv0 * material.scale, in.depth).a * in.color.a, 0.0, 1.0);
    }
    return clamp(a, 0.0, 1.0);
}

@fragment
fn fs_decal(in: VertexOut) -> @location(0) vec4<f32> {
    // Pass 0x8: as pass 0x2, but the slot's base colour 0x00FFFFFF has alpha 0, so As = 0 is written.
    return fogged(in, vec4<f32>(shade(in).rgb, 0.0));
}

// The environment map's city and garage objects (FUN_00563C58), with the alpha the intensity sprite after them leaves:
// it writes camera.time.w where the frame's alpha is below 0x80 (DATE 1, DATM 0) and skips the rest (GU-126).
fn env_kept(a: f32) -> f32 {
    return select(camera.time.w, 1.0, a >= 127.5 / 128.0);
}

// The slot's base colour 0x00FFFFFF: As = 0.
@fragment
fn fs_env_source(in: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(shade(in).rgb, env_kept(0.0));
}

@fragment
fn fs_env_opaque(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    return vec4<f32>(c.rgb, env_kept(frame_alpha(in, gs_alpha)));
}

// The class-2 templates: failing texels keep everything. Unblended the colour and the alpha are one draw, blended
// `fs_template_pass`'s colour is followed by this one with the alpha mask.
@fragment
fn fs_env_template(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (c.a <= TEMPLATE_ALPHA_REF) {
        discard;
    }
    return vec4<f32>(c.rgb, env_kept(c.a));
}

@fragment
fn fs_env_cutout(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (c.a >= CUTOUT_ALPHA_REF) {
        discard;
    }
    return vec4<f32>(c.rgb, env_kept(c.a));
}

@fragment
fn fs_base_color(in: VertexOut) -> @location(0) vec4<f32> {
    // `ambient_body` and the props of pass 0x20 (As from `vs_prop_default`): alpha test always, ps2blend Cd Cs 0 As 0 = (Cd − Cs)·As + Cs (pipeline `inverse`), As = the
    // texture alpha × the instance's base-colour alpha (the traffic fade f, GU-115; 0 = opaque).
    let c = shade(in);
    return fogged(in, vec4<f32>(c.rgb, clamp(c.a, 0.0, 1.0)));
}

// VU program 1's byte factor I (`loi` 0x3B807FED at 0x25D), a hair under 1 / 255: a 255 byte gives 0.99998.
const VU_BYTE: f32 = 0.0039214999;

fn train_diffuse(in: VertexOut, s: vec3<f32>, q: vec4<f32>) -> vec4<f32> {
    let t = gs_sample(base_tex, in.uv0, in.depth);
    let tb = floor(t * vec4<f32>(255.0, 255.0, 255.0, 128.0) + 0.5);
    let cv3 = floor(vec4<f32>(s, 1.0) * q * vec4<f32>(vec3<f32>(128.0), 128.0));
    return min(floor(tb * cv3 / 128.0), vec4<f32>(255.0));
}

// GU-128: train.shadert. A failed diffuse writes depth only. Both earlier failures write
// RGB only, and the white first pass reaches at most 63 (GREATER 63).
@fragment
fn fs_train_alpha(in: VertexOut) -> @location(0) vec4<f32> {
    let q = floor(min(in.color * 255.0 + 0.5, vec4<f32>(255.0))) * VU_BYTE;
    let a3 = train_diffuse(in, vec3<f32>(1.0), q).a;
    if (a3 > 2.0) {
        return vec4<f32>(0.0, 0.0, 0.0, a3 / 128.0);
    }
    if (camera.time.z > 0.5) {
        let e = textureSampleLevel(env_tex, env_sampler, 0.5 * (0.4 * in.clip_xy + in.clip_n.xy) + 0.5, 0.0);
        let f = clamp((in.clip_n.z + 1.0) * 1.5, 0.5, 1.0);
        let a2 = floor(floor(e.a * 128.0 + 0.5) * floor(64.0 * f) / 128.0);
        if (a2 > 63.0) {
            return vec4<f32>(0.0, 0.0, 0.0, a2 / 128.0);
        }
    }
    discard;
    // WGSL asks for a value here too (DX12 and the browser refuse the shader without one).
    return vec4<f32>(0.0);
}

@fragment
fn fs_train(in: VertexOut) -> @location(0) vec4<f32> {
    // train.shadert (PS2), drawn by the segment draw FUN_00213DD0 with state 1 = `dir` and program 1 (FUN_002A4DE0(0,
    // 0)) under the car's own rig (FUN_00258750(1.0, …, the car's position, 3), instance rig; vu1.md "Program 1"):
    // every lit pass is ftoi0(min(rig, 1) × (vertex byte · I) × mem 42), GS-modulated by its texel ((T · C) >> 7). The
    // vertex bytes are the mesh's Cpv through FUN_002A9F20 (⌊min(c · 255 + 0.5, 255)⌋); mem 42 = the stored basecolor
    // (the instance colour is the neutral 0x80FFFFFF, FUN_002AD1D8) × 128 / 255 (`modulate`), alpha (a + 1) >> 1.
    var s = vec3<f32>(1.0);
    if (in.rig_ambient.w > 0.0) {
        s = min(in.rig_color, vec3<f32>(1.0));
    }
    let q = floor(min(in.color * 255.0 + 0.5, vec4<f32>(255.0))) * VU_BYTE;
    // Pass 3: the diffuse (%0), basecolor 255 → mem 42 = (128, 128); ps2blend 0 0 As Cs (= Cs), alpharef 5
    // GREATER (AREF 2), failalpha depthonly.
    let c3 = train_diffuse(in, s, q);
    if (c3.a > 2.0) {
        return fogged(in, vec4<f32>(c3.rgb / 255.0, 1.0));
    }
    // Where pass 3 fails (depth only): pass 1, texture %1 = `none` (white, 0x80), basecolor 22 → mem 42 = (22 · 128 /
    // 255, 64), normal blend over the frame: As = 63 of 128 for a 255 vertex (64 · 0.99998), which fails `alpharef 127`
    // (AREF 63) but `failalpha rgbonly` still blends the colour.
    let cv1 = floor(vec4<f32>(s, 1.0) * q * vec4<f32>(vec3<f32>(22.0 * 128.0 / 255.0), 64.0));
    let c1 = min(floor(cv1 * vec4<f32>(255.0, 255.0, 255.0, 128.0) / 128.0), vec4<f32>(255.0));
    var rgb = c1.rgb / 255.0;
    var alpha = c1.a / 128.0;
    // Pass 2, when the view drew the map: the class draw FUN_003B6558 binds the environment map (city root +0x1D0, the
    // map manager, +0x28) as the pass's texture and uploads mem 53 = (0.4, 0.5, 1, 1.5); program 7's texgen lays it at
    // 0.5 · (0.4 · clip.xy + n_c.xy) + 0.5 with colour (128, 128, 128, ⌊64 · F⌋) (basecolor 255 / 127 under `modulate`),
    // F = clamp((n_c.w + 1) · 1.5, 0.5, 1), normal-blended over pass 1 (`ps2blend Cs Cd As Cd`; `failalpha rgbonly`
    // blends where the alpha test fails): `lighting::train_reflection_alpha`, folded as `envmap::fold_normal`.
    if (camera.time.z > 0.5) {
        let e = textureSampleLevel(env_tex, env_sampler, 0.5 * (0.4 * in.clip_xy + in.clip_n.xy) + 0.5, 0.0);
        let f = clamp((in.clip_n.z + 1.0) * 1.5, 0.5, 1.0);
        let a2 = clamp(e.a * floor(64.0 * f) / 128.0, 0.0, 1.0);
        let a1 = clamp(alpha, 0.0, 1.0);
        let a = 1.0 - (1.0 - a1) * (1.0 - a2);
        if (a > 0.0) {
            rgb = (rgb * a1 * (1.0 - a2) + e.rgb * a2) / a;
        }
        alpha = a;
    }
    return fogged(in, vec4<f32>(rgb, alpha));
}

// `.type` materials (mc3_assets::gs, R-08). `alpharef 5` → AREF (5 + (5 >> 7)) >> 1 = 2 of 128.
const TYPE_CUTOUT_REF: f32 = 2.0 / 128.0;

@fragment
fn fs_blend_always(in: VertexOut) -> @location(0) vec4<f32> {
    // Normal blend, alpha test ALWAYS (`emissive_*`, `default`, `ambient_shadow` in the traffic pass, `train_shadow`).
    return fogged(in, shade(in));
}

@fragment
fn fs_type_cutout(in: VertexOut) -> @location(0) vec4<f32> {
    // ps2blend 0 0 As Cs 0 (= Cs), alphafunc greater, alpharef 5 (`train_people` / `train_inside`).
    let c = shade(in);
    if (c.a <= TYPE_CUTOUT_REF) {
        discard;
    }
    // Cs (blending off): the colour is the source's whatever As, and the frame alpha is As (GU-128).
    return fogged(in, vec4<f32>(c.rgb, clamp(gs_alpha, 0.0, 1.0)));
}

@fragment
fn fs_type_cutout_fail(in: VertexOut) -> @location(0) vec4<f32> {
    // AFAIL ZB_ONLY (`failalpha depthonly`): the failing texels write depth only (the pipeline masks colour).
    let c = shade(in);
    if (c.a > TYPE_CUTOUT_REF) {
        discard;
    }
    return c;
}

@fragment
fn fs_type_source(in: VertexOut) -> @location(0) vec4<f32> {
    // Cs (blending off, `aa_trim` / `aa_chrome`) over the defaults' alpha test NOTEQUAL 0.
    let c = shade(in);
    if (c.a <= 0.0) {
        discard;
    }
    // Blending off: the frame alpha is As (GU-128).
    return fogged(in, vec4<f32>(c.rgb, clamp(gs_alpha, 0.0, 1.0)));
}

// `lit_textured`: alphafunc greaterequal, alpharef 32 → AREF 16 of 128, failalpha rgbaonly. The GS compares 8-bit
// alpha, so As is taken in whole PS2 units.
const TYPE_GEQUAL_REF: f32 = 16.0;

// The GEQUAL pipelines blend premultiplied (One, OneMinusSrcAlpha), the normal blend's Cs·As + Cd(1 − As) with Cs·As
// formed here: the same for a colour in [0, 1], and for `default_shiny(_rim)` (GU-127) the GS's sum of pass 1's
// normal blend and pass 2's Cs · Ad (Ad = pass 1's As), each pass's colour fogged (both kick with FGE and mem 34.x
// bit 3), clamped once: min(c₁a₁ + Cd(1 − a₁) + c₂a₁, 1).
fn gequal_out(in: VertexOut, c: vec4<f32>) -> vec4<f32> {
    let a = clamp(c.a, 0.0, 1.0);
    if (shiny_set) {
        let c1 = fogged(in, vec4<f32>(shiny_c1, c.a)).rgb;
        let c2 = mix(shiny_term, camera.fog_color.rgb, in.fog);
        return vec4<f32>(min((c1 + c2) * a, vec3<f32>(1.0)), a);
    }
    let f = fogged(in, c);
    return vec4<f32>(clamp(f.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * a, f.a);
}

@fragment
fn fs_type_gequal_pass(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (round(c.a * 128.0) < TYPE_GEQUAL_REF) {
        discard;
    }
    return gequal_out(in, c);
}

@fragment
fn fs_type_gequal_fail(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (round(c.a * 128.0) >= TYPE_GEQUAL_REF) {
        discard;
    }
    return gequal_out(in, c);
}

@fragment
fn fs_additive(in: VertexOut) -> @location(0) vec4<f32> {
    // Pass 0x4: ALPHA 0x48 = Cs * As + Cd (pipeline blend SrcAlpha, One), alpha test ALWAYS. FUN_00256268 sets
    // PRMODE FGE for every city pass, and the GS fogs the source colour towards FOGCOL before blending.
    return fogged(in, shade(in));
}

// GS ALPHA 0x48 (Cs * As >> 7) + Cd with COLCLAMP 0: the sum keeps its low byte, in whole bytes.
fn wrap_add(d: vec3<f32>, s: vec4<f32>) -> vec3<f32> {
    let sum = floor(d * 255.0 + 0.5) + floor(floor(s.rgb * 255.0 + 0.5) * floor(s.a * 128.0 + 0.5) / 128.0);
    return (sum - 256.0 * floor(sum / 256.0)) / 255.0;
}

// The frame so far, for the draws the hardware blend cannot do.
@group(2) @binding(0) var frame_copy: texture_2d<f32>;

@fragment
fn fs_additive_wrap(in: VertexOut) -> @location(0) vec4<f32> {
    // The Disruptor's overlay (FUN_001C70E0 between FUN_0052F058(0) and (1), GS register 0x46; GU-162).
    let s = shade(in);
    return vec4<f32>(wrap_add(textureLoad(frame_copy, vec2<i32>(in.clip.xy), 0).rgb, s), s.a);
}

// PC-only (PC-08): the layers drawn past DLSS's upscale (`Renderer::set_loose`): the scene's depth, at its own size, and
// the jitter it was drawn with (its pixels), then the output's size.
@group(2) @binding(0) var loose_depth: texture_2d<f32>;
@group(2) @binding(1) var<uniform> loose: vec4<f32>;

// How much of the fragment is in front of the scene: the depth test at the nine nearest depths, weighted by a quadratic
// B-spline, so that a small, jittered depth picture cuts a soft and steady edge and not steps.
fn in_front(at: vec4<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(loose_depth));
    let end = vec2<i32>(size) - 1;
    let p = at.xy / loose.zw * size + loose.xy;
    let i = floor(p);
    let f = p - i - 0.5;
    let w = array<vec2<f32>, 3>(0.5 * (0.5 - f) * (0.5 - f), 0.75 - f * f, 0.5 * (0.5 + f) * (0.5 + f));
    let z = at.z - 0.5 / 65535.0;
    var sum = 0.0;
    for (var y = 0; y < 3; y++) {
        for (var x = 0; x < 3; x++) {
            let d = textureLoad(loose_depth, clamp(vec2<i32>(i) + vec2<i32>(x, y) - 1, vec2<i32>(0), end), 0).r;
            sum += select(0.0, w[x].x * w[y].y, z <= d);
        }
    }
    return sum;
}

@fragment
fn fs_loose_translucent(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    return fogged(in, vec4<f32>(c.rgb, max(c.a, 0.0) * in_front(in.clip)));
}

@fragment
fn fs_loose_additive(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    return fogged(in, vec4<f32>(c.rgb, c.a * in_front(in.clip)));
}

@fragment
fn fs_dest_scaled(in: VertexOut) -> @location(0) vec4<f32> {
    // `ps2blend Cd 0 As Cd` (Cd * As + Cd, pipeline blend Dst, One): the source alpha as the colour.
    return vec4<f32>(vec3<f32>(shade(in).a), 0.0);
}

@fragment
fn fs_blend_pass(in: VertexOut) -> @location(0) vec4<f32> {
    // Pass 0x40 / default: alpha test GREATER AREF; passing texels blend and write depth.
    let c = shade(in);
    if (c.a <= material.alpha_ref) {
        discard;
    }
    return fogged(in, c);
}

@fragment
fn fs_prop_pass(in: VertexOut) -> @location(0) vec4<f32> {
    // City prop renderer begin (FUN_0038BE98), passes 2 / 4 / 0x40: blend set 0 (normal), ATST GREATER, AREF 0x2D
    // -> (0x2D + (0x2D >> 7)) >> 1 = 22 of 128, fog on.
    let c = shade(in);
    if (c.a <= 22.0 / 128.0) {
        discard;
    }
    return fogged(in, c);
}

@fragment
fn fs_water(in: VertexOut) -> @location(0) vec4<f32> {
    // City water: the state defaults table 0x615D10 (FUN_002A4EF0): ATST NOTEQUAL, AREF 0, AFAIL KEEP; blend set 0;
    // z write.
    let c = shade(in);
    if (c.a <= 0.0) {
        discard;
    }
    return fogged(in, c);
}

// City water's pass 1 (city.md "Water"): `colorwrite a` (only the frame alpha), `texture %0` modulated by the vertex
// colour at basecolor alpha 127 → (127 + 1) >> 1 = 64 of 128, the texture matrix scales / scalet 0.25 with only a
// `slidet` (1 · frac(0.04 t) + 0.5; U without a slide scales about the centre, 0.5 − 0.25 / 2, FUN_002AF440), and the
// slot's default test NOTEQUAL 0 with AFAIL KEEP (As = 0 leaves the frame alpha). Passes 2 / 3 are `colorwrite rgb`,
// so this As is the alpha the water leaves (GU-128). Drawn with depth before `fs_water`'s colour (pipeline
// `water_alpha`).
@fragment
fn fs_water_alpha(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = vec2<f32>(in.uv0.x * 0.25 + 0.375, in.uv0.y * 0.25 + 0.5 + fract(0.04 * camera.time.x));
    let a = water_alpha(gs_sample(base_tex, uv, in.depth).a, in.color.a, 64.0);
    if (a == 0.0) {
        discard;
    }
    return vec4<f32>(0.0, 0.0, 0.0, clamp(a, 0.0, 1.0));
}

@fragment
fn fs_translucent(in: VertexOut) -> @location(0) vec4<f32> {
    // road_reflector.shadert: ps2blend Cs Cd As Cd (normal blend), alpharef 0 (GREATER).
    let c = shade(in);
    if (c.a <= 0.0) {
        discard;
    }
    return fogged(in, c);
}

// The city blend pass's alpha reference: DAT_00615B3C = 0xCC (no writer in the image), written to the render-state
// AREF slot by the instance/placement renderer begin (0x256984) and converted as (v + (v >> 7)) >> 1 = 102 of 128.
const CITY_BLEND_ALPHA_REF: f32 = 102.0 / 128.0;

// City class-2 templates hdr_object / doublesided / double_sided_hdr_object: alpharef 45 → (45 + (45 >> 7)) >> 1 = 22
// of 128, alphafunc GREATER (city.md "Class-2 templates").
const TEMPLATE_ALPHA_REF: f32 = 22.0 / 128.0;
// city_window_cutout: alpharef 250 → 125 of 128, alphafunc LESS, failalpha RGB only.
const CUTOUT_ALPHA_REF: f32 = 125.0 / 128.0;

@fragment
fn fs_template_pass(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (c.a <= TEMPLATE_ALPHA_REF) {
        discard;
    }
    return fogged(in, c);
}

@fragment
fn fs_template_fail(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (c.a > TEMPLATE_ALPHA_REF) {
        discard;
    }
    return fogged(in, c);
}

@fragment
fn fs_cutout_pass(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (c.a >= CUTOUT_ALPHA_REF) {
        discard;
    }
    return fogged(in, c);
}

@fragment
fn fs_cutout_fail(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (c.a < CUTOUT_ALPHA_REF) {
        discard;
    }
    return fogged(in, c);
}

@fragment
fn fs_city_blend_pass(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (c.a <= CITY_BLEND_ALPHA_REF) {
        discard;
    }
    return fogged(in, c);
}

@fragment
fn fs_alpha_fail(in: VertexOut) -> @location(0) vec4<f32> {
    // AFAIL FB_ONLY with the material's reference: texels failing the GREATER test still blend, without depth.
    let c = shade(in);
    if (c.a > material.alpha_ref) {
        discard;
    }
    return fogged(in, c);
}

@fragment
fn fs_city_blend_fail(in: VertexOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (c.a > CITY_BLEND_ALPHA_REF) {
        discard;
    }
    return fogged(in, c);
}

// The PS2 look (camera.time.y > 0): the GS picks the level from Q, not from screen derivatives: every texture's TEX1
// is LCM 0, L 0, K −4 (tex.md) and its bind FUN_002B8718 adds the detail bias (GU-194; time.y = −K with it), so LOD =
// log2(1 / Q) + K = log2(w) − time.y with Q = 1 / clip w (vu1.md; the texture matrix does not enter it). The vehicle
// classes that send their textures' registers themselves (carpaint, car_window, carbon fibre, the tyre and the lights)
// have the plain −4. The nearest-mip filter MMIN 4 takes round(LOD) clamped to [0, MXL] (MXL = the
// stored levels − 1; PCSX2's GSDrawScanline: + 0.5, truncate). Otherwise the GPU's own level.
fn gs_sample(t: texture_2d<f32>, uv: vec2<f32>, depth: f32) -> vec4<f32> {
    let own = material.kind == 5u || (material.flags & 0x02003000u) != 0u || (material.flags & 0x48000000u) == 0x40000000u;
    let level = clamp(floor(log2(max(depth, 1e-6)) - select(camera.time.y, 4.0, own) + 0.5), 0.0, f32(textureNumLevels(t) - 1u));
    return select(textureSampleBias(t, tex_sampler, uv, camera.picture.w), textureSampleLevel(t, tex_sampler, uv, level), camera.time.y > 0.0);
}

// CLAMP_1 = 5 (clamp u and v) for a texture bound through the repeating sampler: `__metalflake__`, the 256 × 256 render
// texture of the paint map and the frame copies, whose set-up FUN_002CD0E0 calls vt+0x40(1, 1) (0x2CD14C), as
// FUN_00561540 does for `__envmap__` (`env_sampler`); `__specular__` (FUN_003B5214) is left repeating.
fn clamp_uv(t: texture_2d<f32>, uv: vec2<f32>) -> vec2<f32> {
    let half = 0.5 / vec2<f32>(textureDimensions(t));
    return clamp(uv, half, 1.0 - half);
}

// The GS's MODULATE of a texel (0..1, 1 = 255) by a vertex colour (1 = 0x80) in whole bytes: the bilinear texel and the
// VU's ftoi0 colour each lose their fraction, then (T · C) >> 7, clamped at 255 (GU-184). The 1e-3 keeps an exact
// byte that the float form puts a hair below itself.
fn gs_modulate(t: vec3<f32>, c: vec3<f32>) -> vec3<f32> {
    let tb = floor(t * 255.0 + 1e-3);
    let cb = min(floor(c * 128.0 + 1e-3), vec3<f32>(255.0));
    return min(floor(tb * cb / 128.0), vec3<f32>(255.0)) / 255.0;
}

fn water_alpha(texel: f32, vertex: f32, scale: f32) -> f32 {
    // NOTEQUAL 0 is tested independently by each pass, before either RGB blend.
    return clamp(floor(texel * vertex * scale + 1e-3) / 128.0, 0.0, 1.0);
}

// City water (water.shadert, city.md "Water"): passes 2 and 3 sample the base texture with the texture matrix
// uv * 0.5 + (frac(slides), frac(slidet)), slides = ±frac(0.013 t) + 0.5 (sawtooth), slidet = frac(0.023 t) + 0.5,
// each blended (Cs − Cd)·As + Cd with Cs = texture × vertex colour and As = texture alpha × vertex alpha × 100/128
// (basecolor alpha 200 → (200 + 1) >> 1). Two such blends equal one with colour (c3·a3 + c2·a2·(1 − a3)) / a and
// a = 1 − (1 − a2)(1 − a3), which is what this returns. Pass 1 already wrote alpha and depth.
fn water(in: VertexOut) -> vec4<f32> {
    let t = camera.time.x;
    let v = 0.5 + fract(0.023 * t);
    let uv2 = in.uv0 * 0.5 + fract(vec2<f32>(0.5 + fract(0.013 * t), v));
    let uv3 = in.uv0 * 0.5 + fract(vec2<f32>(0.5 - fract(0.013 * t), v));
    let s2 = gs_sample(base_tex, uv2, in.depth);
    let s3 = gs_sample(base_tex, uv3, in.depth);
    let a2 = water_alpha(s2.a, in.color.a, 100.0);
    let a3 = water_alpha(s3.a, in.color.a, 100.0);
    let c2 = s2.rgb * in.color.rgb;
    let c3 = s3.rgb * in.color.rgb;
    let a = 1.0 - (1.0 - a2) * (1.0 - a3);
    if (a <= 0.0) {
        return vec4<f32>(0.0);
    }
    let premul = c3 * a3 + c2 * a2 * (1.0 - a3);
    return vec4<f32>(clamp(premul / a, vec3<f32>(0.0), vec3<f32>(1.0)), a);
}

// The rig colour clamped ≤ 1 (VU `miniw`), its ambient first raised to amb + (1 − amb) · lift for rig materials with
// texgen (aa_trim's draw setup FUN_003BB620 re-uploads the colour matrix through FUN_002AE1D0 with that ambient).
fn rig_lit(in: VertexOut) -> vec3<f32> {
    var lift = 0.0;
    // Bits 19, 25, 26: the third brake light, the emissive lights and `colored_glass`, lifted by the car's light levels
    // (GU-172, `Renderer::set_car_lights`; 0 for `default_shiny`, which has the third brake's passes).
    if ((material.flags & (32u | 16384u | 524288u | 33554432u | 67108864u)) != 0u) {
        lift = material.texgen.w;
    }
    return min(in.rig_color + (vec3<f32>(1.0) - in.rig_ambient.rgb) * lift, vec3<f32>(1.0));
}

// `shade_layers` with the frame alpha the GS leaves (`gs_alpha` / `gs_keep`; the shaded alpha unless a pass sets it).
fn shade(in: VertexOut) -> vec4<f32> {
    gs_set = false;
    gs_keep = false;
    shiny_set = false;
    let c = shade_layers(in);
    if (!gs_set) {
        gs_alpha = c.a;
    }
    return c;
}

// The garage library's `garage_lightmap_subtract` templates (GU-167, city.md "Garage light maps"): pass 2 lays the light
// map (UV1) over pass 1 with GS ALPHA 0x81 = (Cd - Cs) * As, colour only. The alpha stays pass 1's: basecolor alpha 0 on
// the walls (`keep` 0), the base texture's on the reflecting floor (`keep` 1), which phase 4 reads.
fn garage_lightmap(base: vec4<f32>, light: vec4<f32>, keep: f32) -> vec4<f32> {
    // The blend unit's (Cd - Cs) * As >> 7, in whole bytes.
    let a = floor(light.a * 128.0 + 1e-3);
    let c = floor(max(floor(base.rgb * 255.0 + 0.5) - floor(light.rgb * 255.0 + 0.5), vec3<f32>(0.0)) * a / 128.0);
    return vec4<f32>(c / 255.0, base.a * keep);
}

// The garage libraries' parked car (`garage_car_*`, GU-182, city.md "The parked car"), VU program 0: the colour table's
// entry, × the light factor for a `lighting dir` pass, and the reflection at 0.5 · (0.2 · clip.xy + n_c.xy) + 0.5
// (0x124..0x18E). The colour of the mode's visible pass; mode 0's reflection is added by the GEQUAL entries.
fn garage_car(mode: u32, t: vec4<f32>, r: vec4<f32>, v: vec4<f32>, light: f32) -> vec4<f32> {
    if (mode == 1u) {
        return vec4<f32>(gs_modulate(r.rgb, v.rgb * (255.0 / 128.0)), 1.0);
    }
    if (mode == 2u) {
        return r;
    }
    let c = gs_modulate(t.rgb, v.rgb * light);
    if (mode == 3u) {
        return vec4<f32>(c, 1.0);
    }
    return vec4<f32>(c, clamp(t.a * v.a, 0.0, 1.0));
}

// The material's passes folded into one colour and the alpha its blend uses.
fn shade_layers(in: VertexOut) -> vec4<f32> {
    if (material.kind == 3u) {
        return water(in);
    }
    var base_uv = in.uv0 + fract(material.uv_scroll * camera.time.x);
    if ((material.flags & 16u) != 0u) {
        base_uv = in.uv0 * material.scale + fract(material.uv_scroll * camera.time.x + material.slide);
    }
    if ((material.flags & 32u) != 0u) {
        // VU program 6's texgen (batch loop 0x160..0x1AD, vu1.md): (u, v) = mem 53.x · clip.xy (before the divide) + the
        // normal's clip xy, through the texture matrix (scale, slide), perspective-correct (STQ with Q = 1 / w).
        base_uv = texgen_scale() * (material.texgen.x * in.clip_xy + in.clip_n.xy) + material.texgen.z;
    }
    // Carbon fibre's pass 1 (flags bit 13): STQ = (UV · mem 52.x − mem 52.y) · Q (program 12, 0xA2..0xBA).
    if ((material.flags & 8192u) != 0u) {
        base_uv = in.uv0 * material.texgen.x - material.texgen.y;
    }
    // The rider classes' texgen (flags bit 27; program 9): s · (mem 53.x · clip.xy + n_c.xy) + 0.5, s the class's
    // FUN_003B5F50 scale (× the view's field-of-view factor) or the template's 0.5. Bit 28: a single program-9 pass
    // draws its base texture there (bit 29: `__envmap__`, when the view drew it).
    var rider_s = material.texgen.x;
    if (material.texgen.z > 0.5) {
        rider_s = rider_s * camera.view.x;
    }
    let rider_uv = rider_s * (material.tint.x * in.clip_xy + in.clip_n.xy) + 0.5;
    if ((material.flags & 268435456u) != 0u) {
        base_uv = rider_uv;
    }
    var base_sample = gs_sample(base_tex, base_uv, in.depth);
    if ((material.flags & 536870912u) != 0u && camera.time.z > 0.5) {
        base_sample = textureSampleLevel(env_tex, env_sampler, base_uv, 0.0);
    }
    // The chrome classes' `__envmap__` / `__specular__` (flags bits 10 / 11, R-11), when the view drew the map.
    if ((material.flags & 1024u) != 0u && camera.time.z > 0.5) {
        base_sample = textureSampleLevel(env_tex, env_sampler, base_uv, 0.0);
    }
    if ((material.flags & 2048u) != 0u && camera.time.z > 0.5) {
        base_sample = textureSampleLevel(specular_tex, tex_sampler, base_uv, 0.0);
    }
    let window_sample = gs_sample(layer_tex, in.uv1, in.depth);
    let detail_sample = gs_sample(layer_tex, in.uv0 * material.scale, in.depth);

    var base = material.base_color;
    if ((material.flags & 1u) != 0u) {
        // Textured: the material's colour factor (glTF baseColorFactor; 1 unless the shader sets a base colour,
        // e.g. the city's class-2 `hdr_object` tint) multiplies the texture, as the GS base colour does.
        base = base_sample * material.base_color;
    } else {
        // Untextured (debug/collision): simple directional shading so shapes read.
        let n = normalize(in.normal);
        let light = max(dot(n, normalize(vec3<f32>(0.4, 1.0, 0.3))), 0.0);
        base = vec4<f32>(base.rgb * (0.35 + 0.65 * abs(light)) * (0.75 + 0.25 * abs(n.y)), base.a);
    }
    // Source alpha As for single-texture materials (texture x vertex alpha; 1.0 = PS2 0x80). Layered materials
    // use base alpha as the window mask instead (their passes set their own state), so they report 1.
    var alpha = 1.0;
    if (material.kind == 0u && (material.flags & 1u) != 0u) {
        alpha = base.a * in.color.a;
    }
    var rgb = base.rgb * in.color.rgb;
    // The unlit programs' one texture (the city, the props, the unlit models): the GS's whole bytes (GU-184).
    if ((material.flags & 9u) == 1u && material.kind != 5u) {
        rgb = gs_modulate(base_sample.rgb, material.base_color.rgb * in.color.rgb);
    }
    if (material.kind == 7u) {
        let mode = u32(material.tint.x);
        let r = gs_sample(layer_tex, 0.5 * (0.2 * in.clip_xy + in.clip_n.xy) + 0.5, in.depth);
        let light = select(1.0, max(in.uv1.x, camera.view.y), material.tint.y > 0.5);
        let c = garage_car(mode, base_sample, r, in.color, light);
        gs_set = true;
        // The last As: the reflection's (decal), × the vertex alpha for `rubber` (modulate); `chrome` has basecolor
        // alpha 0; `colored_glass` keeps the frame's below AREF 63 (`failalpha rgbonly`), `lit_textured` writes none.
        gs_alpha = r.a;
        if (mode == 0u) {
            shiny_c1 = c.rgb;
            shiny_term = r.rgb;
            shiny_set = true;
            return vec4<f32>(min(c.rgb + r.rgb, vec3<f32>(1.0)), c.a);
        }
        if (mode == 1u) { gs_alpha = 0.0; }
        if (mode == 2u) { gs_keep = round(r.a * 128.0) < 63.0; }
        if (mode == 3u) { gs_alpha = r.a * in.color.a; }
        if (mode == 4u) { gs_keep = true; }
        return c;
    }
    if (material.kind == 6u) {
        let light = vec4<f32>(gs_modulate(window_sample.rgb, in.color.rgb), window_sample.a);
        return garage_lightmap(vec4<f32>(rgb, base.a * in.color.a), light, material.tint.a);
    }
    // VU program 15 on a `.type` model (flags bit 2, kind 0, no bit 3; GU-125, `lighting::program15_bytes`): the colour
    // ftoi0(min(rig, 1) × mem 42) with alpha ftoi0(mem 42.w), no vertex colour, then the GS's (T · C) >> 7. mem 42 =
    // tint (the pass's, PS2 units) × the instance colour; without a rig (no light grid) the rig term is 1.
    if ((material.flags & 12u) == 4u && material.kind == 0u) {
        var lit = vec3<f32>(1.0);
        if (in.rig_ambient.w > 0.0) {
            lit = min(in.rig_color, vec3<f32>(1.0));
        }
        let cv = floor(vec4<f32>(lit, 1.0) * material.tint * in.color * 128.0);
        let tb = floor(base * vec4<f32>(255.0, 255.0, 255.0, 128.0) + 0.5);
        let c = min(floor(tb * cv / 128.0), vec4<f32>(255.0));
        rgb = c.rgb / 255.0;
        alpha = c.a / 128.0;
    }
    if ((material.flags & 134217728u) != 0u) {
        let fold = rider_fold(in, rider_uv, min(rgb, vec3<f32>(1.0)), alpha, base_sample.a);
        return vec4<f32>(clamp(fold.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(fold.a, 0.0, 1.0));
    }
    // Car parts of the lit programs 1 (its lit branch) and 6–17 (flags bit 3): colour = clamp(rig) × mem 42, mem 42 =
    // the first pass's basecolor × (1 for `texcombine modulate2x`, 128 / 255 otherwise, `decal` included: TEX0 is
    // always MODULATE); tint = (rgb scale, alpha). tint.x < 0 (the texture alone) only in exports before 2026-12-13.
    if ((material.flags & 8u) != 0u && in.rig_ambient.w > 0.0) {
        if (material.tint.x < 0.0) {
            rgb = base.rgb;
        } else {
            rgb = base.rgb * rig_lit(in) * material.tint.rgb;
        }
        alpha = base.a * material.tint.w;
        // The pass's own As, which the GS writes to the frame whatever the blend (GU-128).
        var src_a = alpha;
        // flags bit 7: the blend writes Cs whatever the alpha (`ps2blend 0 0 As Cs 0`): opaque.
        if ((material.flags & 128u) != 0u) {
            alpha = 1.0;
        }
        if ((material.flags & 64u) != 0u) {
            rgb = rig_lit(in) * in.color.rgb;
            alpha = in.color.a;
            src_a = alpha;
        }
        // VU program 1's lit branch (flags bit 15; vu1.md "Program 1", 0x25C..0x2AE): min(rig, 1) × (+128 bytes / 255)
        // × mem 42, the alpha byte included (the renderer puts `_DENT`.w's raw byte in the vertex alpha). The vertex
        // colour is exported as bytes / 128, so × 128 / 255.
        // GU-127: in the VU's integers, as `fs_train` and `lighting::builtin_lit_bytes` / `gs_modulate`: the colour
        // ftoi0(min(rig, 1) × byte · I × mem 42) (I a hair under 1 / 255, so a 255 byte under a saturated rig and mem
        // 42 = 128 gives 127), then the GS's (T · C) >> 7 with the texel's alpha of 0x80.
        if ((material.flags & 32768u) != 0u && material.tint.x >= 0.0 && (material.flags & 64u) == 0u) {
            let q = floor(min(in.color * 128.0 + 0.5, vec4<f32>(255.0))) * VU_BYTE;
            let cv = floor(vec4<f32>(rig_lit(in), 1.0) * q * material.tint * 128.0);
            let tb = floor(base * vec4<f32>(255.0, 255.0, 255.0, 128.0) + 0.5);
            let c = min(floor(tb * cv / 128.0), vec4<f32>(255.0));
            rgb = c.rgb / 255.0;
            src_a = c.a / 128.0;
            if ((material.flags & 128u) == 0u) {
                alpha = src_a;
            }
        } else if ((material.flags & 32768u) != 0u && material.tint.x >= 0.0) {
            rgb = rgb * in.color.rgb * (128.0 / 255.0);
            alpha = alpha * in.color.a * (128.0 / 255.0);
            src_a = src_a * in.color.a * (128.0 / 255.0);
        }
        // An opaque (`ps2blend 0 0 As Cs`) single pass leaves its As in the frame, not the 1 its blend is drawn with
        // (the GS's ALPHA_1 does not touch A). Folded multi-pass materials (bits 12..14, 18, 19, 21..26) set theirs
        // below or keep the shaded alpha.
        if ((material.flags & 128u) != 0u && (material.flags & 132935680u) == 0u) {
            gs_alpha = clamp(src_a, 0.0, 1.0);
            gs_set = true;
        }
    }
    // masked_chrome (flags bit 14; vu1.md "`masked_chrome`"), when the view drew the map: pass 1 (`colorwrite a`)
    // writes texture %0's alpha As1 = texel alpha × 0x80 / 128 to the frame, pass 2 draws `__envmap__` at the texgen
    // (texgen.y · (texgen.x · clip.xy + n_c.xy) + texgen.z) × the class's basecolor (`texcombine modulate`: the chrome
    // colour, tint.rgb) with ALPHA 0x54, (Cs − Cd)·Ad + Cd: drawn as a normal blend with As = Ad. Program 7's texgen
    // colour (flags bit 16, masked_chrome) is (1, 1, 1, F) × mem 42, no rig; program 17's (the rims) the lifted rig.
    if ((material.flags & 16384u) != 0u && camera.time.z > 0.5) {
        let muv = texgen_scale() * (material.texgen.x * in.clip_xy + in.clip_n.xy) + material.texgen.z;
        var e = textureSampleLevel(env_tex, env_sampler, muv, 0.0);
        // Flags bit 17: the rims' `more_chrome_wheel` whose second layer binds `__specular__`.
        if ((material.flags & 131072u) != 0u) {
            e = textureSampleLevel(specular_tex, tex_sampler, muv, 0.0);
        }
        var lit = rig_lit(in);
        if ((material.flags & 65536u) != 0u) {
            lit = vec3<f32>(1.0);
        }
        rgb = e.rgb * lit * material.tint.rgb;
        alpha = clamp(base.a * material.tint.w, 0.0, 1.0);
        // `sprocket` (GU-127, `envmap::sprocket_alpha`): pass 1 writes (At · C) >> 7 with C = ftoi0(255 · I · 128) = 127.
        if (material.mask_alpha > 0.0) {
            alpha = floor(floor(base.a * 128.0 + 0.5) * material.mask_alpha / 128.0) / 128.0;
        }
        // The last pass of every masked template is `colorwrite rgba` under an always-passing test (masked_chrome,
        // `more_chrome_wheel`, `sprocket`, `bike_brake_rotor_no_glow`: `alphafunc always`; `brake_rotor`,
        // `bike_brake_rotor`: GEQUAL AREF 0; `car_decal_chrome` inherits pass 1's always), so the frame keeps its As =
        // the map texel's alpha × the program's alpha lane / 128 (GU-128, `envmap::masked_frame_alpha`): program 7's
        // ftoi0(F · mem 42.w) with F = 1 (mem 53.y = 1), programs 6 / 17's texgen branch ftoi0(min(rig.w, 1) · mem
        // 42.w) with rig.w = mem 31.w = 1 (mem 28..30.w = 0), so mem 42.w (tint.w). The rims' `tex_overlay` writes its
        // pass 1's (program 17, `colorwrite rgba`; pass 2 is rgb), the same value. `bike_brake_rotor` writes pass 3's
        // below.
        gs_alpha = clamp(e.a * material.tint.w, 0.0, 1.0);
        gs_set = true;
        // Flags bit 18: the rims' `tex_overlay_chrome_wheel_hi_lod` (`envmap::overlay_pass`): that chrome is pass 1,
        // opaque (`ps2blend 0 0 As Cs`); pass 2, program 1's unlit branch (a fresh pass: passthru, texsrc 0), lays the
        // base texture × the inherited basecolor (the rim colour) under `modulate` (× 128 / 255) over it by the texel
        // alpha, rgb only.
        if ((material.flags & 262144u) != 0u) {
            rgb = mix(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), base.rgb * material.tint.rgb * (128.0 / 255.0), clamp(base.a, 0.0, 1.0));
            alpha = 1.0;
        }
    }
    // `bike_brake_rotor` (flags bit 22): pass 1's alpha, the chrome's coverage, is scaled by the brake temperature (mem
    // 42.w; the PS2 draws nothing of a cold ring). Pass 3: the texture × the lifted rig × the basecolor over the
    // chrome, by the same alpha: both normal blends folded into one fragment.
    if ((material.flags & 4194304u) != 0u) {
        alpha = alpha * material.glow.x;
        let a3 = clamp(base.a * material.glow.x, 0.0, 1.0);
        let c3 = clamp(base.rgb * rig_lit(in) * material.tint.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        let a = 1.0 - (1.0 - alpha) * (1.0 - a3);
        if (a > 0.0) {
            rgb = (clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * alpha * (1.0 - a3) + c3 * a3) / a;
        }
        alpha = a;
        // Pass 3 (`colorwrite rgba`, GEQUAL AREF 0, `failalpha rgbaonly`) is the last to write the frame alpha: its As
        // (GU-128), drawn whether or not the view drew the map.
        gs_alpha = a3;
        gs_set = true;
    }
    // `brake_caliper`'s pass 2 (flags bit 21): the dot texture added by pass 1's alpha.
    if ((material.flags & 2097152u) != 0u) {
        let ad = clamp(base.a * material.tint.w * in.color.a * (128.0 / 255.0), 0.0, 1.0);
        let dot = textureSample(layer_tex, tex_sampler, material.texgen.y * (material.texgen.x * in.clip_xy + in.clip_n.xy) + material.texgen.z);
        rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)) + dot.rgb * ad;
    }
    // The rims' `default_shiny_rim` (flags bit 19) / `_no_alpha` (bit 20) pass 2, when the view drew the map: program
    // 11's texgen (`envmap::shiny_add` / `shiny_blend`; class mem 53 = (0.8, 0.2, 0.8, 1)), the map at texgen.y ·
    // (texgen.x · clip.xy + n_c.xy) + texgen.z. "add": × 32 / 128 added by pass 1's frame alpha (`ps2blend Cs 0 Ad Cd`,
    // folded into pass 1's normal blend); "no_alpha": laid over pass 1 by its alpha × ⌊128 · F⌋ / 128.
    // Bit 1: the pass's texture is the layer texture (the pumpkin head's `fx_rider_vinyl_dot`), drawn whether or not
    // the view drew the map.
    let shiny_own = (material.flags & 2u) != 0u;
    if ((material.flags & 524288u) != 0u && (camera.time.z > 0.5 || shiny_own)) {
        let suv = texgen_scale() * (material.texgen.x * in.clip_xy + in.clip_n.xy) + material.texgen.z;
        var e = textureSampleLevel(env_tex, env_sampler, suv, 0.0);
        if ((material.flags & 131072u) != 0u) {
            e = textureSampleLevel(specular_tex, tex_sampler, suv, 0.0);
        }
        if (shiny_own) {
            e = textureSampleLevel(layer_tex, tex_sampler, suv, 0.0);
        }
        let c1 = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        let fresnel = clamp(in.clip_n.z + 1.0, 0.2, 0.8);
        if ((material.flags & 1048576u) != 0u) {
            let f = floor(128.0 * fresnel) / 128.0;
            rgb = mix(c1, e.rgb, clamp(e.a * f, 0.0, 1.0));
        } else {
            rgb = c1 + e.rgb * (32.0 / 128.0);
            shiny_c1 = c1;
            shiny_term = e.rgb * (32.0 / 128.0);
            shiny_set = true;
        }
        // Pass 2 is `colorwrite rgba`, `alphafunc always` in both templates: the frame keeps its As = the map's alpha
        // × ftoi0(F · mem 42.w) / 128, mem 42.w 64 (basecolor alpha 127) or 128 (255) (GU-128,
        // `envmap::shiny_frame_alpha`). The pumpkin head binds %1 directly, with the same pass state.
        let w = select(64.0, 128.0, (material.flags & 1048576u) != 0u);
        gs_alpha = clamp(e.a * floor(w * fresnel) / 128.0, 0.0, 1.0);
        gs_set = true;
    }
    // `carpaint_novinyl`'s pass 2 (flags bit 23, GU-12), when the view drew the map: program 7's texgen at pass 1's
    // (texgen), the map × 255 / 128 laid over by its alpha × ⌊128 · F⌋ / 128, F = clamp((n_c.w + 1) · 0.99, 0.2, 0.9)
    // (`envmap::paint_fresnel`).
    if ((material.flags & 8388608u) != 0u && camera.time.z > 0.5) {
        let puv = texgen_scale() * (material.texgen.x * in.clip_xy + in.clip_n.xy) + material.texgen.z;
        let e = textureSampleLevel(env_tex, env_sampler, puv, 0.0);
        let f = floor(128.0 * clamp((in.clip_n.z + 1.0) * 0.99, 0.2, 0.9)) / 128.0;
        rgb = mix(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), min(e.rgb * (255.0 / 128.0), vec3<f32>(1.0)), clamp(e.a * f, 0.0, 1.0));
    }
    // `rubber`'s pass 2 (flags bit 24, GU-172), when the view drew the map: the map (bit 17: `__specular__`) × 63 / 128
    // laid over by its alpha × ⌊128 · clamp(n_c.w + 1, 0.8, 1)⌋ / 128 (`envmap::rubber_pass`).
    if ((material.flags & 16777216u) != 0u && camera.time.z > 0.5) {
        let ruv = texgen_scale() * (material.texgen.x * in.clip_xy + in.clip_n.xy) + material.texgen.z;
        var r = textureSampleLevel(env_tex, env_sampler, ruv, 0.0);
        if ((material.flags & 131072u) != 0u) {
            r = textureSampleLevel(specular_tex, tex_sampler, ruv, 0.0);
        }
        let f = floor(128.0 * clamp(in.clip_n.z + 1.0, 0.8, 1.0)) / 128.0;
        rgb = mix(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), r.rgb * (63.0 / 128.0), clamp(r.a * f, 0.0, 1.0));
    }
    // The tyres' pass 2 (flags bit 30; program 10, class draw FUN_003BF000), when the view drew the map:
    // `__specular__` × 127 / 128 added by pass 1's frame alpha, the texel's (ALPHA 0x58; `envmap::tyre_pass`). Its own
    // As is 0 (mem 52.w).
    if ((material.flags & 1073741824u) != 0u) {
        gs_alpha = clamp(base.a * material.tint.w, 0.0, 1.0);
        gs_set = true;
        if (camera.time.z > 0.5) {
            let tuv = texgen_scale() * (material.texgen.x * in.clip_xy + in.clip_n.xy) + material.texgen.z;
            let s = textureSampleLevel(specular_tex, tex_sampler, tuv, 0.0);
            rgb = min(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)) + s.rgb * (127.0 / 128.0) * min(base.a * material.tint.w, 255.0 / 128.0), vec3<f32>(1.0));
            gs_alpha = 0.0;
        }
    }
    // `car_window`'s second pass (flags bit 12; VU program 10 0x39A..0x3E9, vu1.md "specular2_dc"), when the view drew
    // the map: texture 1 (`__envmap__`) at STQ = 1 · (mem 53.x · clip.xy + n_c.xy) + 0.5 (the template's texture matrix:
    // scale 1, slide 0.5; perspective-correct), colour (127, 127, 127, 255 · F) under modulate (TCC 1), the class's
    // normal blend over pass 1: both folded into one normal-blended fragment (`envmap::fold_normal`).
    if ((material.flags & 4096u) != 0u && camera.time.z > 0.5) {
        // GU-173: the matrix scale (compiled 1) is lod 1 × the view's factor (FUN_003B7FC8 → FUN_003B5F50).
        let e = textureSample(env_tex, env_sampler, camera.view.x * (material.texgen.x * in.clip_xy + in.clip_n.xy) + 0.5);
        let a2 = clamp(e.a * in.fresnel, 0.0, 1.0);
        let c1 = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        let a1 = clamp(alpha, 0.0, 1.0);
        let a = 1.0 - (1.0 - a1) * (1.0 - a2);
        if (a > 0.0) {
            rgb = (c1 * a1 * (1.0 - a2) + e.rgb * (127.0 / 128.0) * a2) / a;
        }
        alpha = a;
        // Both passes draw under the template's one state (`alphafunc always`, `colorwrite rgba`): the frame keeps
        // pass 2's As (GU-128).
        gs_alpha = a2;
        gs_set = true;
    }
    // `colored_glass`'s pass 2 (flags bit 26, GU-172), when the view drew the map: `__envmap__` at 0.5 · (0.9 · clip.xy +
    // n_c.xy) + 0.5 × 1 by its alpha × the vertex's ⌊128 · F⌋ / 128, normal-blended over pass 1 (its alpha test drops
    // only the alpha and depth writes: `failalpha rgbonly`), folded as `car_window`'s (`envmap::glass_alpha`).
    if ((material.flags & 67108864u) != 0u && camera.time.z > 0.5) {
        // GU-173: the second layer's scale (compiled 0.5) is lod 1 × the view's factor (FUN_003B7600).
        let e = textureSampleLevel(env_tex, env_sampler, camera.view.x * (0.9 * in.clip_xy + in.clip_n.xy) + 0.5, 0.0);
        let a2 = clamp(e.a * in.fresnel, 0.0, 1.0);
        let c1 = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        let a1 = clamp(alpha, 0.0, 1.0);
        let a = 1.0 - (1.0 - a1) * (1.0 - a2);
        if (a > 0.0) {
            rgb = (c1 * a1 * (1.0 - a2) + e.rgb * a2) / a;
        }
        alpha = a;
        // Pass 1 is `colorwrite rgb`; pass 2 `colorwrite rgba` with `alphafunc greaterequal`, `alpharef 127` (AREF
        // (127 + 0) >> 1 = 63 of 128) and `failalpha rgbonly`: only its passing texels write their As (GU-128).
        gs_alpha = a2;
        gs_keep = round(e.a * in.fresnel * 128.0) < 63.0;
        gs_set = true;
    } else if ((material.flags & 67108864u) != 0u) {
        // Without the view's map the port leaves pass 2 out, and pass 1 writes no alpha.
        gs_keep = true;
        gs_set = true;
    }
    // The emissive lights' program 10 pass 2 (flags bit 25, GU-172), when the view drew the map: `__envmap__` at 0.5 ·
    // (0.8 · clip.xy + n_c.xy) + 0.5 (the template's matrix, scale 0.5, slide 0.5) × 127 / 128 by its alpha × the
    // vertex's ⌊255 · F⌋ / 128, normal-blended over pass 1 (ALPHA 0x44) and folded with it as `car_window`'s
    // (`envmap::emissive_alpha`, `fold_normal`). Only with mem 40.x bit 0 (texgen.z, `Renderer::set_car_mem40`,
    // `envmap::specular2_pass2`): the class uploads no mem 40, so the car's x or the tyre's 3 (GU-126).
    if ((material.flags & 33554432u) != 0u && camera.time.z > 0.5 && (u32(material.texgen.z + 0.5) & 1u) != 0u) {
        // GU-173: the lights' class draws set the reflection layer's scale to lod 1 × the view's factor.
        let e = textureSample(env_tex, env_sampler, camera.view.x * (0.8 * in.clip_xy + in.clip_n.xy) + 0.5);
        let a2 = clamp(e.a * in.fresnel, 0.0, 1.0);
        let c1 = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        let a1 = clamp(alpha, 0.0, 1.0);
        let a = 1.0 - (1.0 - a1) * (1.0 - a2);
        if (a > 0.0) {
            rgb = (c1 * a1 * (1.0 - a2) + e.rgb * (127.0 / 128.0) * a2) / a;
        }
        alpha = a;
        // One state for both passes (`alphafunc always`; the colour mask the lights draw under): pass 2's As (GU-128).
        gs_alpha = a2;
        gs_set = true;
    }
    // Carbon fibre's passes 2 and 3 (flags bit 13; program 12 0x3F6..0x468, vu1.md "carbon_fiber_dc"), when the view
    // drew the map, over pass 1 (ALPHA 0x0A: Cs, its alpha As = texel alpha written to the frame, `colorwrite rgba`):
    // pass 2 `__specular__` at 0.5 · (0.2 · clip.xy + n_c.xy) + 0.5 (I = 0.2; the template's matrix, scale 0.5, slide
    // 0.5) × (90, 90, 50) / 128, ALPHA 0x58 (Cs · Ad + Cd); pass 3 `__envmap__` at 0.5 · (0.8 · clip.xy + n_c.xy) + 0.5
    // × 127 / 128, ALPHA 0x44 (normal) with As = texel alpha × the vertex's ⌊128 · F⌋ / 128. Each result clamped (GS).
    // texgen.z: the mem 40.x the material draws with (`Renderer::set_car_mem40`, `envmap::carbon_mem40`): pass 2 with
    // bit 0, passes 2 and 3 only when x & 3 ≠ 0 (0x3F6 / 0x41E).
    let carbon_x = u32(material.texgen.z + 0.5);
    if ((material.flags & 8192u) != 0u && camera.time.z > 0.5 && (carbon_x & 3u) != 0u) {
        let ad = min(base.a * material.tint.w, 255.0 / 128.0);
        // GU-173: the instance's only texture-matrix record (+0x1C, compiled 0.5) is rescaled to lod 1 × the view's factor
        // (FUN_003B8430 → FUN_003B5F50).
        if ((carbon_x & 1u) != 0u) {
            let sp = textureSampleLevel(specular_tex, tex_sampler, camera.view.x * (0.2 * in.clip_xy + in.clip_n.xy) + 0.5, 0.0);
            rgb = min(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)) + sp.rgb * vec3<f32>(90.0, 90.0, 50.0) / 128.0 * ad, vec3<f32>(1.0));
        }
        let e = textureSampleLevel(env_tex, env_sampler, camera.view.x * (0.8 * in.clip_xy + in.clip_n.xy) + 0.5, 0.0);
        rgb = mix(rgb, e.rgb * (127.0 / 128.0), clamp(e.a * in.fresnel, 0.0, 1.0));
        // `colorwrite rgba`, `alphafunc always` for all three: pass 3's As stays in the frame (GU-128).
        gs_alpha = clamp(e.a * in.fresnel, 0.0, 1.0);
        gs_set = true;
    }
    if (material.kind == 4u) {
        // city_specular: pass 1 base x vertex colour at basecolor 127 (tint.rgb = 127 / 255); pass 2 the reflection
        // texture x vertex colour, added (Cs − 0)·As + Cd with As = texture alpha x vertex alpha x 100 / 128 (tint.a).
        let r = gs_sample(layer_tex, in.reflect_uv, in.depth);
        rgb = rgb * material.tint.rgb;
        unfogged_add = r.rgb * in.color.rgb * clamp(r.a * in.color.a * material.tint.a, 0.0, 1.0);
    }
    if (material.kind == 5u) {
        // carpaint_3pass_dc (vu1.md program 13). Pass 1, when the car has its paint map (flags bit 1): the map
        // (`__metalflake__`) at the texgen (u, v) = CarPaintEnvScale · clip.xy + (clip-space normal).xy through the
        // texture matrix (scale 1, slide 0.5), modulate2x with the lit colour. tint = (EnvScale, FresnelMin,
        // FresnelMax, FresnelScale).
        // The lit colour: with the car rig set, the rig × mem 42 (basecolor × instance colour, neutral, × 1.0 for
        // `texcombine modulate2x`: 0xFF = 255 / 128 in PS2 units); else the old stand-in (vertex colour × 2, GU-42).
        var lit = in.color.rgb * 2.0;
        if (in.rig_ambient.w > 0.0) {
            lit = min(in.rig_color, vec3<f32>(1.0)) * (255.0 / 128.0);
        }
        // The frame alpha (GU-126): carpaint's list is `colorwrite rgba`, `alphafunc always` (`gs::CARPAINT_STATES`), so
        // each pass writes its As and the last one drawn stays. Passes 1 / 2 send the lit colour, whose alpha lane is
        // min(rig.w, 1) × mem 42.w = 0x80 (inference: the rig's w row as programs 6 / 17, mem 31.w = 1): As = the texel's.
        gs_alpha = base.a;
        gs_set = true;
        if ((material.flags & 2u) != 0u) {
            // GU-173: the first layer's scale (compiled 1) is lod 1 × the view's factor (FUN_003B6DC8 → FUN_003B5F50).
            // Its texgen set is program 13's vf21, 0.2 · clip.xy + n_c.xy (0xC0..0xC2, stored with the colour at 0xE8).
            let uv = camera.view.x * (0.2 * in.clip_xy + in.clip_n.xy) + 0.5;
            let paint = gs_sample(base_tex, clamp_uv(base_tex, uv), in.depth);
            rgb = clamp(paint.rgb * lit, vec3<f32>(0.0), vec3<f32>(1.0));
            gs_alpha = paint.a;
        }
        // Pass 2 (flags bit 2): the vinyl (`__decal__`) on the model UVs, modulate2x with the lit vertex colour,
        // blended (Cs − Cd)·As + Cd with As = vinyl alpha × vertex alpha.
        if ((material.flags & 4u) != 0u) {
            let v = gs_sample(layer_tex, in.uv0, in.depth);
            let vinyl = clamp(v.rgb * lit, vec3<f32>(0.0), vec3<f32>(1.0));
            rgb = mix(rgb, vinyl, clamp(v.a * in.color.a, 0.0, 1.0));
            gs_alpha = v.a;
        }
        // Pass 3 (texture 2, `__envmap__`), when the view drew the map: STQ = vf17, `CarPaintEnvScale` · clip.xy +
        // n_c.xy (0xBE..0xC0, kept at +128.zw by 0xD5 / 0xD9 / 0xE1; not divided by w) through the template's texture matrix (scale 1, slide 0.5), colour
        // (1, 1, 1, Fresnel) × mem 42 (rgb 0xFF: × 255 / 128 under modulate), TCC 1, normal blend: the map's texel
        // × 255 / 128 laid over the paint with As = its alpha × the Fresnel term.
        if (camera.time.z > 0.5) {
            // GU-173: program 13 runs every texgen set through the one texture matrix at VU mem 16..18 (vu1.md
            // "`carpaint_3pass_dc`"), the +0x1C record the class draw rescales: lod 1 × the view's factor.
            let e = textureSample(env_tex, env_sampler, camera.view.x * (material.tint.x * in.clip_xy + in.clip_n.xy) + 0.5);
            let reflection = min(e.rgb * (255.0 / 128.0), vec3<f32>(1.0));
            rgb = mix(rgb, reflection, clamp(e.a * in.fresnel, 0.0, 1.0));
            // Pass 3's As = (At · ⌊128 · F⌋) >> 7 (`envmap::paint_frame_alpha`): the gu128_onoff save's body alpha.
            gs_alpha = floor(floor(e.a * 128.0 + 0.5) * floor(128.0 * in.fresnel) / 128.0) / 128.0;
        }
    }
    if (material.kind == 1u) {
        rgb = rgb + window_sample.rgb * material.tint.rgb * base.a;
    } else if (material.kind == 2u) {
        rgb = rgb * (1.0 - detail_sample.a);
    }
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(alpha, 0.0, 1.0));
}

// mcColorFilter (FUN_001DD9E0): one full-screen untextured sprite, GS ALPHA_1 0x44 = (Cs - Cd) * As + Cd, no Z write,
// frame alpha masked. Drawn with a single oversized triangle.
@vertex
fn vs_fullscreen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_color_filter() -> @location(0) vec4<f32> {
    return camera.color_filter;
}

// The environment map's sky (FUN_00562F68 → FUN_0025C1E8 with the second mesh): fog off (state 2 = 0), blend set 5
// (Cs) with ABE on, colour mask 0xF: the texel × the vertex colour and its alpha written as they are.
@fragment
fn fs_env_sky(in: VertexOut) -> @location(0) vec4<f32> {
    return clamp(shade(in), vec4<f32>(0.0), vec4<f32>(1.0));
}

// `__specular__` (FUN_003B53A8): the whole map as a 64 × 64 sprite (UVs 0 .. 256), RGBAQ 0x80FFFFFF halved in RGB
// (0x7F) under modulate, every channel overwritten.
@fragment
fn fs_env_specular(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let t = textureSampleLevel(base_tex, tex_sampler, pos.xy / 64.0, 0.0);
    return vec4<f32>(t.rgb * (127.0 / 128.0), t.a);
}

// The environment map's backdrop (FUN_00562F68 → FUN_00562D90, manager +0x28D0 = 1 from the constructor): a sprite
// over the whole 256 × 256 target with UVs u0 .. u0 + width, 0 .. height (u0 = the camera heading's offset,
// camera.time.z of the map's uniform as a fraction of the width), RGBAQ 0x80FFFFFF halved in RGB (0x7F), blend set
// 1 (Cs + Cd), colour mask 7.
@fragment
fn fs_env_backdrop(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = vec2<f32>((pos.x - 0.5) / 256.0 + camera.time.z, (pos.y - 0.5) / 256.0);
    let t = textureSampleLevel(base_tex, tex_sampler, uv, 0.0);
    return vec4<f32>(gs_modulate(t.rgb, vec3<f32>(127.0 / 128.0)), 1.0);
}

// The environment map's glows (FUN_005641E8 → FUN_00254130 → the sprite program 21): the corners come in the map's
// NDC (`envmap::glow_triangles`), the colour on the PS2 scale; z 0 (ZTST ALWAYS, no z write) and no fog.
@vertex
fn vs_env_glow(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = vec4<f32>(v.position.xy, 0.0, 1.0);
    out.depth = 1.0;
    out.color = v.color;
    out.uv0 = v.uv0;
    out.uv1 = v.uv1;
    out.normal = v.normal;
    out.fog = 0.0;
    return out;
}

// Its colour: the texel × the vertex colour (TFX modulate), added by As (ALPHA 0x48, Cs·As + Cd) for every fragment
// (AFAIL RGB_ONLY still writes RGB).
@fragment
fn fs_env_glow(in: VertexOut) -> @location(0) vec4<f32> {
    let t = gs_sample(base_tex, in.uv0, in.depth);
    return vec4<f32>(t.rgb * in.color.rgb, clamp(t.a * in.color.a, 0.0, 1.0));
}

// Its alpha: As written as it is where the test GREATER 0x20 (material.alpha_ref) passes.
@fragment
fn fs_env_glow_alpha(in: VertexOut) -> @location(0) vec4<f32> {
    let a = gs_sample(base_tex, in.uv0, in.depth).a * in.color.a;
    if (a <= material.alpha_ref) {
        discard;
    }
    return vec4<f32>(0.0, 0.0, 0.0, clamp(a, 0.0, 1.0));
}

// Stealth's cloaked car body (abilities.md "Powerup holder", vu1.md `distort_dc`): the car draw copies the view into
// the 256 × 256 render texture `__metalflake__` and draws the body through `distort.shadert` (VU1 program 16). Its
// STQ: (u, v) = clip.xy / w + mem 51.x · n_c.xy (mem 51.x = DAT_00616320 = −0.045, n_c the normal through the clip
// matrix), then (4u, −4v, 1) through the template's texture matrix (scales / slides 0.5: s = 0.5 x + 0.5) and × Q.
// The clip matrix (mem 20..23 = mem 4..7 × the model) carries the camera's ×4 guard band: FUN_0052E1C0 uploads mem
// 4..7 as the view-projection with its x and y columns × camera +0x198 = 0.25 (the constructor's, 0x530E74), so the
// PS2's clip.xy / w and n_c.xy are a quarter of the port's and the ×4 undoes it: s = 0.5 (u + mem 51.x · n.xy) + 0.5,
// t = −0.5 (v + mem 51.x · n.y) + 0.5 in the port's clip space, the screen onto the copy once (GU-103), interpolated
// perspective-correct; the render texture clamps (CLAMP 5) and filters bilinearly (TEX1 0x121). The colour: the rig with the cloak's lights (colours zeroed, ambient 0.5) × mem 42
// (basecolor 0x80FFFFFF → 1), modulate2x: the texel itself.
// Per model (`Distort`): mem 51.x in material.texgen.x (the cloak's −0.045, the Shield's −0.033 · glow), mem 53 in
// material.tint, mem 42 in material.base_color (rgb byte / 255, alpha byte / 128), flags bit 1: the third pass
// samples the model's own texture (layer_tex) instead of `__envmap__`.
@vertex
fn vs_cloak(v: VertexIn) -> VertexOut {
    var out = scene_vertex(v);
    // clip_xy / clip_n.xy are already the PS2's quartered values (scene_vertex, GU-180), so this is the program's own
    // (4u, −4v) through the 0.5 / 0.5 matrix: 2u + 0.5 = 0.5 · the port's u + 0.5 (`distort_copy_st`).
    let uv = out.clip_xy / out.clip.w + material.texgen.x * out.clip_n.xy;
    out.reflect_uv = vec2<f32>(2.0 * uv.x + 0.5, -2.0 * uv.y + 0.5);
    out.fog = 0.0;
    return out;
}

// The distort rig's direction, in the material's slide / pad words (unused by `distort.shadert`'s draw).
fn material_light_dir() -> vec3<f32> {
    return vec3<f32>(material.slide.x, material.slide.y, material.glow.x);
}

@fragment
fn fs_cloak(in: VertexOut) -> @location(0) vec4<f32> {
    // The rig (one direction, `material_light_dir`, its grey colour texgen.z, the ambient texgen.y, clamped at
    // 1) × mem 42 under modulate2x; the cloak's and the Shield's (colours 0, ambient 0.5) leave the texel.
    let n = normalize(in.normal);
    let lit = 2.0 * min(material.texgen.y + material.texgen.z * max(0.0, -dot(material_light_dir(), n)), 1.0);
    // Pass 0 and the 768..771 pass: the copy at the distortion coordinates, normal blend, twice. The copies write RGB
    // only (colour mask 7 / FBMSK 0xFF000000), so the texel alpha is the car paint render's 0x80 (FUN_002CE830's
    // alpha-only sprite, customisation.md): As = 1 and the two passes give the copy itself (1 − (1 − a)² with a = 1).
    let s = textureSample(base_tex, tex_sampler, clamp_uv(base_tex, in.reflect_uv)).rgb * material.base_color.rgb * lit;
    let a = clamp(material.base_color.a, 0.0, 1.0);
    let a2 = 1.0 - (1.0 - a) * (1.0 - a);
    // The 772..775 pass: the model's texture at its UVs (flags bit 2: Ice's `fx_icecube`), else `noalpha` (alpha 0),
    // which changes nothing.
    var t = vec4<f32>(0.0);
    let tm = textureSample(layer_tex, tex_sampler, in.uv0);
    if ((material.flags & 4u) != 0u) {
        t = vec4<f32>(tm.rgb * material.base_color.rgb * lit, clamp(tm.a * material.base_color.a, 0.0, 1.0));
    }
    // The 776..779 pass: the second set mem 53.x · clip.xy + n_c.xy through the template's texture matrix (scales /
    // slides 0.5), colour mem 42 × (1, 1, 1, Fresnel), Fresnel = clamp((n_c.w + 1) · mem 53.w, mem 53.y, mem 53.z) ×
    // the mem 792 `.z` (1), normal blend; the model's texture (flags bit 1) or `__envmap__` when the view drew it. Its
    // clip.xy and n_c.xy carry the guard band's quarter too (scene_vertex): 0.5 · 0.25 in the port's clip space.
    let m53 = material.tint;
    let uv = 0.5 * (m53.x * in.clip_xy + in.clip_n.xy) + 0.5;
    var e = vec4<f32>(0.0);
    let eo = textureSample(layer_tex, tex_sampler, uv);
    let ee = textureSample(env_tex, env_sampler, uv);
    if ((material.flags & 2u) != 0u) {
        e = eo;
    } else if (camera.time.z > 0.5) {
        e = ee;
    }
    let fresnel = clamp((in.clip_n.z + 1.0) * m53.w, m53.y, m53.z);
    let ae = clamp(e.a * material.base_color.a * fresnel, 0.0, 1.0);
    // The blends as one: lerp(lerp(lerp(lerp(D, S, a), S, a), T, t.a), E, ae) = lerp(D, X, A).
    let alpha = 1.0 - (1.0 - a2) * (1.0 - t.a) * (1.0 - ae);
    if (alpha <= 0.0) {
        discard;
    }
    let c = (s * a2 * (1.0 - t.a) * (1.0 - ae) + t.rgb * t.a * (1.0 - ae) + e.rgb * material.base_color.rgb * ae) / alpha;
    return vec4<f32>(c, alpha);
}

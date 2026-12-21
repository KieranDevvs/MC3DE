// The sun (sun.rs, glow.md "Sun"): the occlusion quads into the frame alpha, the chain into mcGlow +0xA4 (the work
// texture: the frame copy, then the halvings), the disc and the billboard.

struct Sun {
    view_proj: mat4x4<f32>,
    scene: vec4<f32>,
    // The occlusion quad, the disc and the billboard: corners −x−y, −x+y, +x−y, +x+y.
    corners: array<vec4<f32>, 12>,
    // The disc's UVs (u0, v0, u1, v1) in the work texture's texels.
    disc_uv: vec4<f32>,
    color1: vec4<f32>,
    color2: vec4<f32>,
    // Per chain sprite: the destination, then the source rectangle (x0, y0, x1, y1).
    sprites: array<vec4<f32>, 16>,
};

@group(0) @binding(0) var<uniform> sun: Sun;
// The scene (the frame copy), the scratch copy of the work texture (the halvings) or the work texture (the disc).
@group(0) @binding(1) var src: texture_2d<f32>;
// Bilinear, clamped (+0x8C | 0x60000: TEX1 0x120).
@group(0) @binding(2) var samp: sampler;
// `fx_hlight_glow` (mcGlow +0x128).
@group(1) @binding(0) var glow_tex: texture_2d<f32>;
@group(1) @binding(1) var glow_samp: sampler;

struct QuadOut {
    @builtin(position) clip: vec4<f32>,
    // (0, 0) at −x−y, (0, 1) at −x+y, (1, 0) at +x−y: the order of the strips' UVs.
    @location(0) uv: vec2<f32>,
};

// Quad `q` (the instance) as the strip FUN_00530200(4, 4) draws: triangles (0, 1, 2) and (1, 2, 3).
@vertex
fn vs_sun(@builtin(vertex_index) i: u32, @builtin(instance_index) q: u32) -> QuadOut {
    let order = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    let k = order[i];
    var out: QuadOut;
    out.clip = sun.view_proj * vec4<f32>(sun.corners[q * 4u + k].xyz, 1.0);
    out.uv = vec2<f32>(f32(k >> 1u), f32(k & 1u));
    return out;
}

// FUN_0024E230's first quad: vertex alpha 0 (As = 0x80 × 0 >> 7), ZTST ALWAYS, alpha only.
@fragment
fn fs_sun_clear() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

// Its second: vertex colour 0x807F7F7F on the white texture (As = 0x80, 1.0 here), ZTST GEQUAL, alpha only.
@fragment
fn fs_sun_mark() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}

// The GS's bilinear in bytes (as fbglow.wgsl, glow.md "GS rounding"): the coordinate to 1 / 16 texel, the texels
// around (u − ½, v − ½) clamped, a + ((b − a) · f >> 4) along u, then along v, each step floored.
fn gs_lerp(a: f32, b: f32, f: f32) -> f32 {
    return a + floor((b - a) * f / 16.0);
}

fn gs_grid(uv: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(floor(uv * 16.0 + 0.001)) - 8;
}

fn src_alpha(p: vec2<i32>) -> f32 {
    let q = clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(src)) - 1);
    return floor(textureLoad(src, q, 0).a * 255.0 + 0.5);
}

// The alpha byte of a GS bilinear sample of `src` at `uv` (texels).
fn src_alpha_bilinear(uv: vec2<f32>) -> f32 {
    let g = gs_grid(uv);
    let b = g >> vec2<u32>(4u);
    let f = vec2<f32>(g & vec2<i32>(15));
    let top = gs_lerp(src_alpha(b), src_alpha(b + vec2<i32>(1, 0)), f.x);
    let bottom = gs_lerp(src_alpha(b + vec2<i32>(0, 1)), src_alpha(b + vec2<i32>(1, 1)), f.x);
    return gs_lerp(top, bottom, f.y);
}

// FUN_0024F198's first quad: the work texture over the result rectangle (UVs (x, y) at −x−y .. (x + w, y + h) at
// +x+y), colour 0x807F7F7F: As = texel × 0x80 >> 7, written as the frame alpha (1.0 = 0x80).
@fragment
fn fs_sun_disc_alpha(in: QuadOut) -> @location(0) vec4<f32> {
    let a = src_alpha_bilinear(mix(sun.disc_uv.xy, sun.disc_uv.zw, in.uv));
    return vec4<f32>(0.0, 0.0, 0.0, min(a / 128.0, 1.0));
}

// Its second: `fx_hlight_glow` × `m_sunColor1` (halved), blended Cs·Ad + Cd by the pipeline.
@fragment
fn fs_sun_disc(in: QuadOut) -> @location(0) vec4<f32> {
    let t = textureSample(glow_tex, glow_samp, in.uv);
    return clamp(t * sun.color1, vec4<f32>(0.0), vec4<f32>(1.0));
}

// FUN_0024FFB0's billboard: `fx_hlight_glow` × `m_sunColor2` (halved), Cs·As + Cd by the pipeline.
@fragment
fn fs_sun_billboard(in: QuadOut) -> @location(0) vec4<f32> {
    let t = textureSample(glow_tex, glow_samp, in.uv);
    return clamp(t * sun.color2, vec4<f32>(0.0), vec4<f32>(1.0));
}

struct WorkOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) sprite: u32,
};

// A chain sprite: a full-target triangle, the destination rectangle by the scissor.
@vertex
fn vs_work(@builtin(vertex_index) i: u32, @builtin(instance_index) s: u32) -> WorkOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: WorkOut;
    out.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    out.sprite = s;
    return out;
}

// The GS sprite's texture coordinate at the destination pixel's integer position.
fn sprite_uv(pos: vec2<f32>, s: u32) -> vec2<f32> {
    let d = sun.sprites[2u * s];
    let r = sun.sprites[2u * s + 1u];
    return r.xy + (floor(pos) - d.xy) * (r.zw - r.xy) / (d.zw - d.xy);
}

// The frame alpha byte (0x80 = the scene's 1.0) of PS2 frame pixel (i, j): the scene's pixel when it is the PS2
// frame's size, else the mean of the scene pixels it covers (GU-128); rows and columns past the frame read its edge.
fn frame_alpha(i: i32, j: i32) -> f32 {
    let q = vec2<f32>(clamp(vec2<i32>(i, j), vec2<i32>(0), vec2<i32>(511, 447)));
    let scale = sun.scene.xy / vec2<f32>(512.0, 448.0);
    let n = vec2<i32>(clamp(ceil(scale), vec2<f32>(1.0), vec2<f32>(8.0)));
    var sum = 0.0;
    for (var a = 0; a < n.x; a++) {
        for (var b = 0; b < n.y; b++) {
            let s = (q + (vec2<f32>(f32(a), f32(b)) + 0.5) / vec2<f32>(n)) * scale;
            let p = clamp(vec2<i32>(floor(s)), vec2<i32>(0), vec2<i32>(sun.scene.xy) - 1);
            sum += textureLoad(src, p, 0).a;
        }
    }
    return floor(sum / f32(n.x * n.y) * 128.0 + 0.5);
}

// FUN_0024DEC8's copy (+0x2BC, the frame, into (5, 5)..(69, 69)): bilinear around (u − ½, v − ½), colour
// 0x80FFFFFF halved (the alpha kept: × 0x80 >> 7), alpha only.
@fragment
fn fs_sun_copy(in: WorkOut) -> @location(0) vec4<f32> {
    let g = gs_grid(sprite_uv(in.pos.xy, in.sprite));
    let b = g >> vec2<u32>(4u);
    let f = vec2<f32>(g & vec2<i32>(15));
    let top = gs_lerp(frame_alpha(b.x, b.y), frame_alpha(b.x + 1, b.y), f.x);
    let bottom = gs_lerp(frame_alpha(b.x, b.y + 1), frame_alpha(b.x + 1, b.y + 1), f.x);
    return vec4<f32>(0.0, 0.0, 0.0, gs_lerp(top, bottom, f.y) / 255.0);
}

// A halving: the previous level (read from the scratch copy) bilinear, the same colour.
@fragment
fn fs_sun_down(in: WorkOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, src_alpha_bilinear(sprite_uv(in.pos.xy, in.sprite)) / 255.0);
}

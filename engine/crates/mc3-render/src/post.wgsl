// Final pass (R-22): copies the scene target to the output with bilinear scaling (render scale) and, when enabled,
// FXAA (the compact edge-directed variant of Lottes' FXAA: luma of the 2x2 diagonal neighbours gives an edge
// direction; two or four taps along it are averaged, keeping the two-tap result when the four-tap one leaves the
// local luma range). An engine option, not a PS2 effect.

struct Post {
    texel: vec2<f32>,   // 1 / scene size
    fxaa: u32,
    ps2: u32,           // 1: the PS2 look's display-buffer copy (see `ps2_texel`)
    level: f32,         // the present's vertex colour / 128 (`fs_level`)
    bloom: f32,         // the bloom's weight (enhance.rs; 0: off)
    sharpen: f32,       // the sharpening, 0..1 (0: off)
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> post: Post;
@group(0) @binding(4) var bloom_tex: texture_2d<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_post(@builtin(vertex_index) i: u32) -> VOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

fn tap(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(src, samp, uv, 0.0).rgb;
}

// The present's modulate: the copy to the display buffer (FUN_001DD580 over a view, FUN_005282E0 elsewhere) draws the
// frame with one vertex colour, texel x colour / 128. Blended as dst x src + dst x src with src = colour / 256; the
// colour is the instance index.
@vertex
fn vs_level(@builtin(vertex_index) i: u32, @builtin(instance_index) level: u32) -> VOut {
    var o: VOut;
    o.pos = vec4<f32>(vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(f32(level) / 256.0, 0.0);
    return o;
}

@fragment
fn fs_level(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.uv.xxx, 1.0);
}

// The PS2 present (FUN_005282E0, R-23): the 512x448 PSMCT32 draw buffer is copied in 32-pixel strips into the
// 16-bit display buffer with DTHE 1; DIMX (GS register 0x44) is never written by the game, so the dither add is 0
// (PCSX2's reset value, GU-74 closed) and each channel is truncated to 5 bits. The present then draws a black line over the top row and the
// left column (FUN_0052A6B8, colour 0x80000000).
fn ps2_texel(p: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    let q = clamp(p, vec2<i32>(0), size - 1);
    if (q.x == 0 || q.y == 0) {
        return vec3<f32>(0.0);
    }
    let c = textureLoad(src, q, 0).rgb;
    // The copy's texel x colour is cut to 5 bits; `fs_level` then lifts the output, so the step is taken at its scale.
    return floor(min(c * post.level * 255.0, vec3<f32>(255.0)) / 8.0 + 1e-3) * 8.0 / 255.0 / post.level;
}

// The display (R-23, GU-178): FUN_00529BC8 sets PMODE 0x8067 (EN1 + EN2, MMOD, ALP 0x80) and the frame flip
// FUN_005280BC keeps circuit 2 on the same 16-bit buffer one line down (DISPFB2 DBY + 1) and 2 clocks right
// (DISPLAY2 DX + 2, MAGH 4: 5 clocks a pixel, so 0.4 pixel); read from the GS registers of a PCSX2 race state. The
// screen is circuit 1 × 128 / 255 + circuit 2 × 127 / 255: each line mixed with the next. Inference: the 0.4-pixel
// shift is taken as a linear mix of the two neighbouring texels (the analogue output between pixels).
fn ps2_display(p: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    let below = p + vec2<i32>(0, 1);
    let c2 = mix(ps2_texel(below, size), ps2_texel(below - vec2<i32>(1, 0), size), 0.4);
    return ps2_texel(p, size) * (128.0 / 255.0) + c2 * (127.0 / 255.0);
}

@fragment
fn fs_post(in: VOut) -> @location(0) vec4<f32> {
    if (post.ps2 != 0u) {
        // Quantise texels first, merge the two display circuits, then the same bilinear stretch as the other modes.
        let size = vec2<i32>(textureDimensions(src));
        let f = in.uv * vec2<f32>(size) - 0.5;
        let b = vec2<i32>(floor(f));
        let w = fract(f);
        let top = mix(ps2_display(b, size), ps2_display(b + vec2<i32>(1, 0), size), w.x);
        let bottom = mix(ps2_display(b + vec2<i32>(0, 1), size), ps2_display(b + vec2<i32>(1, 1), size), w.x);
        return vec4<f32>(mix(top, bottom, w.y), 1.0);
    }
    // The scene's alpha is the frame alpha (the glow's source weight), not coverage: the output is opaque.
    var c = scene_color(in.uv).rgb;
    if (post.sharpen > 0.0) {
        // An unsharp mask kept within the neighbours' range, so that edges get no halo.
        let t = post.texel;
        let n = tap(in.uv - vec2<f32>(0.0, t.y));
        let s = tap(in.uv + vec2<f32>(0.0, t.y));
        let w = tap(in.uv - vec2<f32>(t.x, 0.0));
        let e = tap(in.uv + vec2<f32>(t.x, 0.0));
        let lo = min(c, min(min(n, s), min(w, e)));
        let hi = max(c, max(max(n, s), max(w, e)));
        c = clamp(c + (c - 0.25 * (n + s + w + e)) * post.sharpen * 1.5, lo, hi);
    }
    if (post.bloom > 0.0) {
        // Screen: light adds without cutting off at white.
        let b = min(textureSampleLevel(bloom_tex, samp, in.uv, 0.0).rgb * post.bloom, vec3<f32>(1.0));
        c = 1.0 - (1.0 - c) * (1.0 - b);
    }
    return vec4<f32>(c, 1.0);
}

// The frame at `uv`, through FXAA when it is on.
fn scene_color(uv: vec2<f32>) -> vec4<f32> {
    let centre = vec4<f32>(textureSampleLevel(src, samp, uv, 0.0).rgb, 1.0);
    if (post.fxaa == 0u) {
        return centre;
    }
    let t = post.texel;
    let l_nw = luma(tap(uv + vec2<f32>(-1.0, -1.0) * t));
    let l_ne = luma(tap(uv + vec2<f32>(1.0, -1.0) * t));
    let l_sw = luma(tap(uv + vec2<f32>(-1.0, 1.0) * t));
    let l_se = luma(tap(uv + vec2<f32>(1.0, 1.0) * t));
    let l_m = luma(centre.rgb);
    let l_min = min(l_m, min(min(l_nw, l_ne), min(l_sw, l_se)));
    let l_max = max(l_m, max(max(l_nw, l_ne), max(l_sw, l_se)));

    var dir = vec2<f32>(-((l_nw + l_ne) - (l_sw + l_se)), (l_nw + l_sw) - (l_ne + l_se));
    let reduce = max((l_nw + l_ne + l_sw + l_se) * (0.25 / 8.0), 1.0 / 128.0);
    let rcp_min = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
    dir = clamp(dir * rcp_min, vec2<f32>(-8.0), vec2<f32>(8.0)) * t;

    let two = 0.5 * (tap(uv + dir * (1.0 / 3.0 - 0.5)) + tap(uv + dir * (2.0 / 3.0 - 0.5)));
    let four = two * 0.5 + 0.25 * (tap(uv - dir * 0.5) + tap(uv + dir * 0.5));
    let l_four = luma(four);
    if (l_four < l_min || l_four > l_max) {
        return vec4<f32>(two, centre.a);
    }
    return vec4<f32>(four, centre.a);
}

// The cloak's screen copy (FUN_0052AFB0 from the car draw, abilities.md): one view's rectangle (x, y, w, h as
// fractions of the target) stretched over the 256 × 256 render texture.
@group(0) @binding(3) var<uniform> grab_rect: vec4<f32>;

// The whole frame, texel for texel (`DynKind::AdditiveWrap`).
@fragment
fn fs_copy(in: VOut) -> @location(0) vec4<f32> {
    return textureLoad(src, vec2<i32>(in.pos.xy), 0);
}

@fragment
fn fs_grab(in: VOut) -> @location(0) vec4<f32> {
    return textureSampleLevel(src, samp, grab_rect.xy + in.uv * grab_rect.zw, 0.0);
}

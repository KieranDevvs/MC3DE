// Final pass (R-22): copies the scene target to the output with bilinear scaling (render scale) and, when enabled,
// FXAA (the compact edge-directed variant of Lottes' FXAA: luma of the 2x2 diagonal neighbours gives an edge
// direction; two or four taps along it are averaged, keeping the two-tap result when the four-tap one leaves the
// local luma range). An engine option, not a PS2 effect.

struct Post {
    texel: vec2<f32>,   // 1 / scene size
    fxaa: u32,
    _pad: u32,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> post: Post;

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

@fragment
fn fs_post(in: VOut) -> @location(0) vec4<f32> {
    let centre = textureSampleLevel(src, samp, in.uv, 0.0);
    if (post.fxaa == 0u) {
        return centre;
    }
    let t = post.texel;
    let l_nw = luma(tap(in.uv + vec2<f32>(-1.0, -1.0) * t));
    let l_ne = luma(tap(in.uv + vec2<f32>(1.0, -1.0) * t));
    let l_sw = luma(tap(in.uv + vec2<f32>(-1.0, 1.0) * t));
    let l_se = luma(tap(in.uv + vec2<f32>(1.0, 1.0) * t));
    let l_m = luma(centre.rgb);
    let l_min = min(l_m, min(min(l_nw, l_ne), min(l_sw, l_se)));
    let l_max = max(l_m, max(max(l_nw, l_ne), max(l_sw, l_se)));

    var dir = vec2<f32>(-((l_nw + l_ne) - (l_sw + l_se)), (l_nw + l_sw) - (l_ne + l_se));
    let reduce = max((l_nw + l_ne + l_sw + l_se) * (0.25 / 8.0), 1.0 / 128.0);
    let rcp_min = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
    dir = clamp(dir * rcp_min, vec2<f32>(-8.0), vec2<f32>(8.0)) * t;

    let two = 0.5 * (tap(in.uv + dir * (1.0 / 3.0 - 0.5)) + tap(in.uv + dir * (2.0 / 3.0 - 0.5)));
    let four = two * 0.5 + 0.25 * (tap(in.uv - dir * 0.5) + tap(in.uv + dir * 0.5));
    let l_four = luma(four);
    if (l_four < l_min || l_four > l_max) {
        return vec4<f32>(two, centre.a);
    }
    return vec4<f32>(four, centre.a);
}

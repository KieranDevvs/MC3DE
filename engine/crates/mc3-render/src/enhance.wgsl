// PC-only picture options (enhance.rs): ambient occlusion, road reflections and bloom. Not PS2 effects.

struct Enhance {
    // Camera-relative world position = (b0 + ndc.x * bx + ndc.y * by) * w, with w the view depth.
    b0: vec4<f32>,
    bx: vec4<f32>,
    by: vec4<f32>,
    // Camera-relative world position to clip space.
    proj: mat4x4<f32>,
    // The view's rectangle in the scene target (pixels).
    rect: vec4<f32>,
    // 1 / near, 1 / far, one depth step over w * w, a pixel's height over w.
    depth: vec4<f32>,
    // AO samples (0: off), reflection steps (0: off), reflection strength, the far plane.
    amount: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Enhance;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var color_tex: texture_2d<f32>;
@group(0) @binding(3) var linear_tex: texture_2d<f32>;
@group(0) @binding(4) var input_tex: texture_2d<f32>;
@group(0) @binding(5) var samp: sampler;

const AO_RADIUS: f32 = 1.3;
const RAY_LENGTH: f32 = 90.0;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> VOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

// The view depth of each scene pixel (sample 0 with MSAA).
@fragment
fn fs_linear(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let d = textureLoad(depth_tex, vec2<i32>(at.xy), 0);
    return vec4<f32>(1.0 / mix(u.depth.x, u.depth.y, d), 0.0, 0.0, 1.0);
}

fn in_view(p: vec2<i32>) -> vec2<i32> {
    let lo = vec2<i32>(u.rect.xy);
    return clamp(p, lo, lo + vec2<i32>(u.rect.zw) - 1);
}

fn view_depth(p: vec2<i32>) -> f32 {
    return textureLoad(linear_tex, in_view(p), 0).r;
}

fn position(p: vec2<i32>, w: f32) -> vec3<f32> {
    let t = (vec2<f32>(p) + 0.5 - u.rect.xy) / u.rect.zw;
    return (u.b0.xyz + (t.x * 2.0 - 1.0) * u.bx.xyz + (1.0 - t.y * 2.0) * u.by.xyz) * w;
}

// The surface normal from the depth, over enough pixels that the 16-bit depth's steps do not tilt it.
fn normal_at(p: vec2<i32>, w: f32, here: vec3<f32>) -> vec3<f32> {
    let k = i32(clamp(ceil(u.depth.z * w / (0.15 * u.depth.w)), 1.0, 8.0));
    let dx = vec2<i32>(k, 0);
    let dy = vec2<i32>(0, k);
    let l = view_depth(p - dx);
    let r = view_depth(p + dx);
    let t = view_depth(p - dy);
    let b = view_depth(p + dy);
    // The neighbour on the same surface: the one continuing the depth's slope.
    var h = position(in_view(p + dx), r) - here;
    if (abs(l - w) < abs(r - w)) {
        h = here - position(in_view(p - dx), l);
    }
    var v = position(in_view(p + dy), b) - here;
    if (abs(t - w) < abs(b - w)) {
        v = here - position(in_view(p - dy), t);
    }
    let c = cross(h, v);
    let n = c / max(length(c), 1e-9);
    return select(n, -n, dot(n, here) > 0.0);
}

fn noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(p), vec2<f32>(0.06711056, 0.00583715))));
}

fn scene_pixel(uv: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(uv * vec2<f32>(textureDimensions(linear_tex)));
}

@fragment
fn fs_ao(in: VOut) -> @location(0) vec4<f32> {
    let p = scene_pixel(in.uv);
    let w = view_depth(p);
    // Out in the fog, and where a depth step nears the radius, the depth says nothing about corners.
    let error = u.depth.z * w * w;
    let fade = (1.0 - smoothstep(60.0, 110.0, w)) * (1.0 - smoothstep(0.1, 0.35, error));
    if (fade <= 0.0) {
        return vec4<f32>(1.0);
    }
    let here = position(p, w);
    let n = normal_at(p, w, here);
    let radius = clamp(AO_RADIUS / (u.depth.w * w), 3.0, u.rect.w * 0.12);
    let count = i32(u.amount.x);
    let turn = noise(in.pos.xy) * 6.2831853;
    let bias = 0.02 + 0.002 * w + 1.5 * error;
    var sum = 0.0;
    for (var i = 0; i < count; i++) {
        let f = (f32(i) + 0.5) / f32(count);
        let a = f32(i) * 2.3999632 + turn;
        let q = in_view(p + vec2<i32>(vec2<f32>(cos(a), sin(a)) * radius * sqrt(f)));
        let v = position(q, view_depth(q)) - here;
        let d2 = dot(v, v);
        let near = max(1.0 - d2 / (AO_RADIUS * AO_RADIUS), 0.0);
        sum += near * max(dot(v, n) - bias, 0.0) / sqrt(d2 + 0.01);
    }
    var ao = clamp(1.0 - 4.5 * sum / f32(count), 0.0, 1.0);
    // Lamps, signs and lit windows give light: corners do not darken them.
    let c = textureLoad(color_tex, p, 0).rgb;
    let lit = smoothstep(0.45, 0.85, max(c.r, max(c.g, c.b)));
    ao = mix(ao, 1.0, max(lit, 1.0 - fade));
    return vec4<f32>(ao, 0.0, 0.0, 1.0);
}

// The scene mirrored in level ground: rgb the reflected colour x its weight, a the weight.
@fragment
fn fs_reflect(in: VOut) -> @location(0) vec4<f32> {
    let p = scene_pixel(in.uv);
    let w = view_depth(p);
    let near_enough = 1.0 - smoothstep(70.0, 130.0, w);
    if (near_enough <= 0.0) {
        return vec4<f32>(0.0);
    }
    let here = position(p, w);
    let up = smoothstep(0.9, 0.97, normal_at(p, w, here).y);
    // Below the camera: a car's roof is not a road.
    let ground = up * near_enough * smoothstep(0.4, 0.8, -here.y);
    if (ground <= 0.0) {
        return vec4<f32>(0.0);
    }
    let v = normalize(here);
    // Asphalt is rough: the mirror tilts a little from pixel to pixel, which draws the lights out towards the eye.
    let r1 = noise(in.pos.xy);
    let r2 = noise(in.pos.yx + 37.0);
    let n = normalize(vec3<f32>((r1 - 0.5) * 0.035, 1.0, (r2 - 0.5) * 0.035));
    let ray = reflect(v, n);
    let steps = i32(u.amount.y);
    var last = 0.0;
    var hit = -1.0;
    let start = 0.05 + 2.0 * u.depth.z * w * w;
    for (var i = 0; i < steps; i++) {
        let f = (f32(i) + 0.3 + 0.7 * r2) / f32(steps);
        let t = start + RAY_LENGTH * f * f;
        let c = u.proj * vec4<f32>(here + ray * t, 1.0);
        let ndc = c.xy / c.w;
        if (c.w <= 0.0 || any(abs(ndc) > vec2<f32>(1.0))) {
            break;
        }
        let q = vec2<i32>(u.rect.xy + vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * u.rect.zw);
        let s = view_depth(q);
        let behind = c.w - s;
        if (behind > 0.02 + u.depth.z * s * s && behind < 0.4 + (t - last) * 1.5) {
            hit = t;
            break;
        }
        last = t;
    }
    if (hit < 0.0) {
        return vec4<f32>(0.0);
    }
    var lo = last;
    var hi = hit;
    var at = vec2<f32>(0.0);
    var gap = 0.0;
    for (var i = 0; i < 5; i++) {
        let t = 0.5 * (lo + hi);
        let c = u.proj * vec4<f32>(here + ray * t, 1.0);
        at = c.xy / c.w;
        let q = vec2<i32>(u.rect.xy + vec2<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5) * u.rect.zw);
        gap = c.w - view_depth(q);
        if (gap > 0.0) { hi = t; } else { lo = t; }
    }
    // The ray passed behind something rather than meeting it.
    let solid = 1.0 - smoothstep(0.5, 2.0, abs(gap) - 0.03 * w);
    let edge = smoothstep(0.0, 0.12, 1.0 - max(abs(at.x), abs(at.y)));
    let away = 1.0 - smoothstep(0.6, 1.0, hi / RAY_LENGTH);
    let grazing = pow(1.0 - clamp(-v.y, 0.0, 1.0), 3.0);
    let k = u.amount.z * mix(0.2, 1.0, grazing) * ground * solid * edge * away;
    let px = u.rect.xy + vec2<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5) * u.rect.zw;
    let c = textureSampleLevel(color_tex, samp, px / vec2<f32>(textureDimensions(color_tex)), 0.0).rgb;
    return vec4<f32>(c * k, k);
}

// The noise's blur, one axis a pass, keeping to pixels at the same depth.
fn blur(in: VOut, axis: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(input_tex));
    let p = vec2<i32>(in.pos.xy);
    let w = view_depth(scene_pixel(in.uv));
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var i = -4; i <= 4; i++) {
        let q = clamp(p + axis * i, vec2<i32>(0), size - 1);
        let s = view_depth(scene_pixel((vec2<f32>(q) + 0.5) / vec2<f32>(size)));
        let g = exp(-f32(i * i) / 9.0) * max(1.0 - abs(s - w) / (0.05 * w + 0.1), 0.0);
        sum += textureLoad(input_tex, q, 0) * g;
        total += g;
    }
    return sum / max(total, 1e-5);
}

@fragment
fn fs_blur_x(in: VOut) -> @location(0) vec4<f32> {
    return blur(in, vec2<i32>(1, 0));
}

@fragment
fn fs_blur_y(in: VOut) -> @location(0) vec4<f32> {
    return blur(in, vec2<i32>(0, 1));
}

// The reflections' blur reaches further: a road is no mirror.
@fragment
fn fs_spread_x(in: VOut) -> @location(0) vec4<f32> {
    return blur(in, vec2<i32>(2, 0));
}

@fragment
fn fs_spread_y(in: VOut) -> @location(0) vec4<f32> {
    return blur(in, vec2<i32>(0, 2));
}

// The four texels of a smaller target around a pixel, those at its depth first.
fn upsample(tex: texture_2d<f32>, uv: vec2<f32>, w: f32) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(tex));
    let f = uv * vec2<f32>(size) - 0.5;
    let b = vec2<i32>(floor(f));
    let t = fract(f);
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var i = 0; i < 4; i++) {
        let o = vec2<i32>(i & 1, i >> 1u);
        let q = clamp(b + o, vec2<i32>(0), size - 1);
        let s = view_depth(scene_pixel((vec2<f32>(q) + 0.5) / vec2<f32>(size)));
        let m = mix(1.0 - t, t, vec2<f32>(o));
        let g = (m.x * m.y + 1e-3) / (1e-3 + abs(s - w) / w);
        sum += textureLoad(tex, q, 0) * g;
        total += g;
    }
    return sum / total;
}

// Over the frame: frame x a + rgb (color_tex: the reflections, input_tex: the occlusion).
@fragment
fn fs_composite(in: VOut) -> @location(0) vec4<f32> {
    let w = view_depth(vec2<i32>(in.pos.xy));
    var ao = 1.0;
    var mirror = vec4<f32>(0.0);
    if (u.amount.x > 0.0) {
        ao = upsample(input_tex, in.uv, w).r;
    }
    if (u.amount.y > 0.0) {
        mirror = upsample(color_tex, in.uv, w);
    }
    return vec4<f32>(mirror.rgb, ao * (1.0 - 0.5 * mirror.a));
}

fn box(uv: vec2<f32>, spread: f32) -> vec3<f32> {
    let t = spread / vec2<f32>(textureDimensions(color_tex));
    var c = textureSampleLevel(color_tex, samp, uv, 0.0).rgb * 4.0;
    c += textureSampleLevel(color_tex, samp, uv + t, 0.0).rgb;
    c += textureSampleLevel(color_tex, samp, uv - t, 0.0).rgb;
    c += textureSampleLevel(color_tex, samp, uv + vec2<f32>(t.x, -t.y), 0.0).rgb;
    c += textureSampleLevel(color_tex, samp, uv + vec2<f32>(-t.x, t.y), 0.0).rgb;
    return c / 8.0;
}

// Bloom: only what is bright spreads.
@fragment
fn fs_bright(in: VOut) -> @location(0) vec4<f32> {
    let c = box(in.uv, 1.0);
    let b = max(c.r, max(c.g, c.b));
    return vec4<f32>(c * smoothstep(0.5, 0.95, b), 1.0);
}

@fragment
fn fs_down(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(box(in.uv, 1.0), 1.0);
}

@fragment
fn fs_up(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(box(in.uv, 0.75), 1.0);
}

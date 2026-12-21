// The sense-of-speed effect (sos.rs, glow.md "Sense of speed"): the source pass builds the glow object's 256 × 256
// +0x24 from the frame so far (and, on the plain path, the depth buffer through the fade CLUT); the layers are GS
// sprites of +0x24 over the frame, each a full-target triangle discarding outside its rectangle.

struct Sos {
    scene: vec4<f32>,
    count: vec4<u32>,
    clut: array<vec4<f32>, 64>,
    rects: array<vec4<f32>, 10>,
    colors: array<vec4<f32>, 10>,
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> sos: Sos;
@group(0) @binding(3) var depth: texture_depth_2d;
@group(0) @binding(4) var source: texture_2d<f32>;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) sprite: u32,
};

@vertex
fn vs_sos(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0), k);
}

// The PS2 frame's pixel (i, j) of the scene: the scene pixel when the scene is the PS2 frame's size, else the mean of
// the scene pixels it covers (as the frame-buffer glow, GU-128). Bytes.
fn frame_pixel(i: i32, j: i32) -> vec3<f32> {
    let ps2 = vec2<f32>(512.0, 448.0);
    let q = vec2<f32>(clamp(vec2<i32>(i, j), vec2<i32>(0), vec2<i32>(511, 447)));
    let scale = sos.scene.xy / ps2;
    let n = vec2<i32>(clamp(ceil(scale), vec2<f32>(1.0), vec2<f32>(8.0)));
    var sum = vec3<f32>(0.0);
    for (var a = 0; a < n.x; a++) {
        for (var b = 0; b < n.y; b++) {
            let s = (q + (vec2<f32>(f32(a), f32(b)) + 0.5) / vec2<f32>(n)) * scale;
            sum += textureSampleLevel(frame, samp, s / sos.scene.xy, 0.0).rgb;
        }
    }
    return floor(sum / f32(n.x * n.y) * 255.0 + 0.5);
}

// +0x30 at the PS2 pixel (i, j): CLUT[Z >> 8], Z = ⌊65535 · (1 − depth)⌋ of the scene pixel under its centre. The
// frame's Depth16Unorm holds 65534 − Z (zbuf.rs `stored_z`; the clear 65535 is Z 0).
fn depth_weight(i: i32, j: i32) -> f32 {
    let q = vec2<f32>(clamp(vec2<i32>(i, j), vec2<i32>(0), vec2<i32>(511, 447)));
    let s = vec2<i32>((q + 0.5) * sos.scene.xy / vec2<f32>(512.0, 448.0));
    let d = textureLoad(depth, clamp(s, vec2<i32>(0), vec2<i32>(sos.scene.xy) - 1), 0);
    let z = u32(max(65534 - i32(round(d * 65535.0)), 0));
    let e = z >> 8u;
    return sos.clut[e >> 2u][e & 3u];
}

// +0x34's texel (i, j): copy 1 (the frame, RGB) and copy 2 (+0x30, alpha), each a bilinear 1:1 sprite at the pixel's
// integer position, i.e. the mean of the 2 × 2 pixels up and left of it, RGB × 0x7F >> 7.
fn p34(i: i32, j: i32) -> vec4<f32> {
    let c = (frame_pixel(i - 1, j - 1) + frame_pixel(i, j - 1) + frame_pixel(i - 1, j) + frame_pixel(i, j)) * 0.25;
    let a = (depth_weight(i - 1, j - 1) + depth_weight(i, j - 1) + depth_weight(i - 1, j) + depth_weight(i, j)) * 0.25;
    return vec4<f32>(floor(floor(c + 0.5) * 127.0 / 128.0), floor(a + 0.5));
}

// Copy 3 (and the fan path's one copy): +0x24's pixel (p, q) samples the 512 × 448 source at (2p, 1.75q), bilinear
// between the texels around (u − ½, v − ½), RGB × 0x7F >> 7, alpha kept.
@fragment
fn fs_sos_source(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy);
    let g = vec2<f32>(2.0 * p.x, 1.75 * p.y) - 0.5;
    let b = vec2<i32>(floor(g));
    let f = g - floor(g);
    if (sos.scene.z != 0.0) {
        let top = mix(p34(b.x, b.y), p34(b.x + 1, b.y), f.x);
        let bottom = mix(p34(b.x, b.y + 1), p34(b.x + 1, b.y + 1), f.x);
        let t = floor(mix(top, bottom, f.y) + 0.5);
        return vec4<f32>(floor(t.rgb * 127.0 / 128.0), t.a) / 255.0;
    }
    let top = mix(frame_pixel(b.x, b.y), frame_pixel(b.x + 1, b.y), f.x);
    let bottom = mix(frame_pixel(b.x, b.y + 1), frame_pixel(b.x + 1, b.y + 1), f.x);
    let t = floor(mix(top, bottom, f.y) + 0.5);
    // FUN_001C9928's Gouraud fan: the centre's alpha to 0x80 at the rim, over the target's −1..1.
    let m = min(max(abs(p.x / 128.0 - 1.0), abs(p.y / 128.0 - 1.0)), 1.0);
    let a = floor(sos.scene.w + (128.0 - sos.scene.w) * m);
    return vec4<f32>(floor(t * 127.0 / 128.0), a) / 255.0;
}

struct MoverOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) alpha: f32,
};

// FUN_001C9C78: a listed traffic car or train drawn into +0x24 with the scene's camera, its alpha byte only
// (`motion_blur`: no test, no blend, texture `none` = white at 0x80).
@vertex
fn vs_sos_mover(@location(0) p: vec3<f32>, @location(5) m0: vec4<f32>, @location(6) m1: vec4<f32>, @location(7) m2: vec4<f32>, @location(8) m3: vec4<f32>, @location(9) alpha: f32) -> MoverOut {
    return MoverOut(sos.view_proj * (mat4x4<f32>(m0, m1, m2, m3) * vec4<f32>(p, 1.0)), alpha);
}

@fragment
fn fs_sos_mover(v: MoverOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, v.alpha / 255.0);
}

// One layer sprite over the frame: the pixel's PS2 position, covered when x0 ≤ 16x < x1 (and y); UV 0.5..255.5
// across the rectangle, bilinear on +0x24 (clamped), modulated by RGBAQ (texel × colour >> 7, clamped), blended
// (Cs − Cd) · As >> 7 + Cd by the pipeline with As = texel alpha × vertex alpha >> 7.
@fragment
fn fs_sos_layer(v: Out) -> @location(0) vec4<f32> {
    let r = sos.rects[v.sprite];
    let p = ((floor(v.pos.xy) + 0.5) * vec2<f32>(512.0, 448.0) / sos.scene.xy - 0.5) * 16.0;
    let fixed = floor(p + 0.5);
    if (fixed.x < r.x || fixed.x >= r.z || fixed.y < r.y || fixed.y >= r.w) {
        discard;
    }
    let uv = vec2<f32>(0.5) + (p - r.xy) / (r.zw - r.xy) * 255.0;
    let t = floor(textureSampleLevel(source, samp, uv / 256.0, 0.0) * 255.0 + 0.5);
    let c = sos.colors[v.sprite];
    let cs = min(floor(t.rgb * c.rgb / 128.0), vec3<f32>(255.0));
    let a = min(floor(t.a * c.a / 128.0), 255.0);
    return vec4<f32>(cs / 255.0, a / 128.0);
}

// The frame-buffer glow's GS sprite chain (fbglow.rs, glow.md "Pass chain"). Every pass is a full-target triangle; the
// fragment works out the GS sprite's texture coordinate at its pixel's integer position, samples bilinearly (the work
// textures' TEX1 0x120, CLAMP 5) and applies the GS modulate / blend in bytes.

struct Glow {
    scene: vec4<f32>,
    params: vec4<u32>,
    min_levels: vec4<f32>,
    taps: array<vec4<f32>, 32>,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> glow: Glow;
// The reflection target of the scene loop's phase 4 (FUN_00562318 .. FUN_00561F18; glow.md "Phase 4").
@group(0) @binding(3) var reflect: texture_2d<f32>;

@vertex
fn vs_glow(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// The GS's bilinear in bytes (GU-128, matched against PCSX2's software renderer, glow.md "GS rounding"): the
// coordinate to 1 / 16 texel, the four texels around (u − ½, v − ½) clamped to the texture (CLAMP 5), then
// a + ((b − a) · f >> 4) along u for both rows and along v between them, each step floored (`fbglow::gs_bilinear`).
fn gs_lerp(a: vec4<f32>, b: vec4<f32>, f: f32) -> vec4<f32> {
    return a + floor((b - a) * f / 16.0);
}

fn src_byte(p: vec2<i32>, size: vec2<f32>) -> vec4<f32> {
    let q = clamp(p, vec2<i32>(0), vec2<i32>(size) - 1);
    return floor(textureLoad(src, q, 0) * 255.0 + 0.5);
}

// The 1 / 16-texel grid point at `uv` less half a texel: the top-left texel and the 4-bit fractions.
fn gs_grid(uv: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(floor(uv * 16.0 + 0.001)) - 8;
}

// Bytes of a GS bilinear sample at the coordinate `uv` (texels) of the bound `size` texture.
fn texel(uv: vec2<f32>, size: vec2<f32>) -> vec4<f32> {
    let g = gs_grid(uv);
    let b = g >> vec2<u32>(4u);
    let f = vec2<f32>(g & vec2<i32>(15));
    let top = gs_lerp(src_byte(b, size), src_byte(b + vec2<i32>(1, 0), size), f.x);
    let bottom = gs_lerp(src_byte(b + vec2<i32>(0, 1), size), src_byte(b + vec2<i32>(1, 1), size), f.x);
    return gs_lerp(top, bottom, f.y);
}

// One PS2 frame pixel (i, j) of the scene: the scene itself when it is the PS2 frame's size, else the mean of the
// scene pixels it covers (GU-128).
fn frame_pixel(i: i32, j: i32) -> vec4<f32> {
    let ps2 = vec2<f32>(512.0, 448.0);
    let q = vec2<f32>(clamp(vec2<i32>(i, j), vec2<i32>(0), vec2<i32>(511, 447)));
    let scale = glow.scene.xy / ps2;
    let n = vec2<i32>(clamp(ceil(scale), vec2<f32>(1.0), vec2<f32>(8.0)));
    var sum = vec4<f32>(0.0);
    for (var a = 0; a < n.x; a++) {
        for (var b = 0; b < n.y; b++) {
            let s = (q + (vec2<f32>(f32(a), f32(b)) + 0.5) / vec2<f32>(n)) * scale;
            sum += textureSampleLevel(src, samp, s / glow.scene.xy, 0.0);
        }
    }
    return sum / f32(n.x * n.y);
}

fn frame_byte(i: i32, j: i32) -> vec4<f32> {
    return floor(frame_pixel(i, j) * 255.0 + 0.5);
}

// Step 1 (packet 0x68BD40): the frame into the 256 × 256 copy, u = 2x, v = 1.75y, texel × 0x7F >> 7, alpha kept.
@fragment
fn fs_glow_copy(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy);
    let uv = vec2<f32>(2.0 * p.x, 1.75 * p.y);
    var t: vec4<f32>;
    if (all(glow.scene.xy == vec2<f32>(512.0, 448.0))) {
        t = texel(uv, glow.scene.xy);
    } else {
        // The GS bilinear between the four PS2 frame pixels (as bytes) around (u − ½, v − ½).
        let g = gs_grid(uv);
        let b = g >> vec2<u32>(4u);
        let f = vec2<f32>(g & vec2<i32>(15));
        let top = gs_lerp(frame_byte(b.x, b.y), frame_byte(b.x + 1, b.y), f.x);
        let bottom = gs_lerp(frame_byte(b.x, b.y + 1), frame_byte(b.x + 1, b.y + 1), f.x);
        t = gs_lerp(top, bottom, f.y);
    }
    return vec4<f32>(floor(t.rgb * 127.0 / 128.0), t.a) / 255.0;
}

// Steps 2..4 (packet 0x68BAC0, then the two threshold sprites): the 256 copy into 128 × 128, × 0x7F >> 7, Cs·As >> 7
// with `m_useFbAlpha` (the frame alpha, 1.0 = 0x80), max(B − m, 0), then B + (B · 127 >> 7) clamped.
@fragment
fn fs_glow_down(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy);
    let t = texel(2.0 * p, vec2<f32>(256.0));
    var c = floor(t.rgb * 127.0 / 128.0);
    if (glow.params.x != 0u) {
        let a = floor(t.a * 128.0 / 255.0 + 0.5);
        c = floor(c * a / 128.0);
    }
    c = max(c - glow.min_levels.rgb, vec3<f32>(0.0));
    c = min(c + floor(c * 127.0 / 128.0), vec3<f32>(255.0));
    return vec4<f32>(c / 255.0, 1.0);
}

// Whether a tap's sprite covers destination row / column `p` (`fbglow::tap_covers`).
fn fb_tap_covers(p: f32, off: f32, horizontal: bool) -> bool {
    return p >= off && (p < 128.0 + off || (!horizontal && off < 0.0));
}

// Step 5: the kept taps, each the source shifted by its offset where the shifted sprite covers the pixel, × (c >> 1)
// >> 7, summed with the GS clamp (all terms are positive, so one clamp at the end is the same).
fn blur(p: f32, q: f32, horizontal: bool) -> vec4<f32> {
    var acc = vec3<f32>(0.0);
    for (var k = 0u; k < glow.params.y; k++) {
        let off = glow.taps[k].x;
        // The horizontal packet (FUN_001C8318) trims each sprite to the buffer on both sides, the vertical one
        // (FUN_001C8608) only above: a tap with x < 0 covers every row, its V running past 128 into the clamp.
        if (!fb_tap_covers(p, off, horizontal)) {
            continue;
        }
        var uv = vec2<f32>(p - off, q);
        if (!horizontal) {
            uv = vec2<f32>(q, p - off);
        }
        let t = texel(uv, vec2<f32>(128.0));
        acc += floor(t.rgb * floor(glow.taps[k].y / 2.0) / 128.0);
    }
    return vec4<f32>(min(acc, vec3<f32>(255.0)) / 255.0, 1.0);
}

@fragment
fn fs_glow_blur_h(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy);
    return blur(p.x, p.y, true);
}

@fragment
fn fs_glow_blur_v(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy);
    return blur(p.y, p.x, false);
}

// Step 6 (packet 0x68BFC0): texels (3, 3)..(128, 128) over the PS2 frame's (0, 0)..(509, 445), × 0xFF >> 7, added by
// the pipeline (Cs + Cd). A scene of another size maps its pixel centres onto the PS2 frame's.
@fragment
fn fs_glow_composite(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = (floor(pos.xy) + 0.5) * vec2<f32>(512.0, 448.0) / glow.scene.xy - 0.5;
    if (p.x >= 509.0 || p.y >= 445.0) {
        discard;
    }
    let uv = vec2<f32>(3.0) + max(p, vec2<f32>(0.0)) * vec2<f32>(125.0 / 509.0, 125.0 / 445.0);
    let t = texel(uv, vec2<f32>(128.0));
    return vec4<f32>(floor(t.rgb * 255.0 / 128.0) / 255.0, 0.0);
}

// Phase 4's two sprites (FUN_00561F18's FUN_002AE670s, glow.md "Phase 4"): the 256 × 256 reflection target over the
// whole PS2 frame (UVs 0..256 over 512 × 448, so u = x / 2, v = y · 256 / 448 at the pixel's integer position),
// bilinear with repeat (TEX1 0x121, CLAMP 0), under RGBAQ 0x80808080 (modulate: the texel). First the colour (mask 7,
// `ALPHA_1` 0x58: Cs·Ad >> 7 + Cd, every pixel as its alpha test fails with AFAIL RGB only), then the alpha (mask 8,
// destination alpha test DATE / DATM 1, TEST 0xC000: only where the frame alpha has bit 7, i.e. ≥ 0x80 = 1.0 here),
// both from the frame alpha before them. Written first into a scene-sized texture (the scene cannot be read while it
// is drawn) as the colour to add and the new alpha, then drawn into the scene (`fs_glow_alpha`).
fn reflect_byte(i: i32, j: i32) -> vec4<f32> {
    return floor(textureLoad(reflect, vec2<i32>(i & 255, j & 255), 0) * 255.0 + 0.5);
}

@fragment
fn fs_glow_phase4(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let a = textureLoad(src, vec2<i32>(floor(pos.xy)), 0).a;
    let p = (floor(pos.xy) + 0.5) * vec2<f32>(512.0, 448.0) / glow.scene.xy - 0.5;
    let g = gs_grid(p * vec2<f32>(256.0 / 512.0, 256.0 / 448.0));
    let b = g >> vec2<u32>(4u);
    let f = vec2<f32>(g & vec2<i32>(15));
    let top = gs_lerp(reflect_byte(b.x, b.y), reflect_byte(b.x + 1, b.y), f.x);
    let bottom = gs_lerp(reflect_byte(b.x, b.y + 1), reflect_byte(b.x + 1, b.y + 1), f.x);
    let t = gs_lerp(top, bottom, f.y) / 255.0;
    // Bytes: the texel, Ad (the port's frame alpha is 1.0 = 0x80) and (Cs · Ad) >> 7.
    let cs = floor(t.rgb * 255.0 + 0.5);
    let ad = floor(a * 128.0 + 0.5);
    let add = floor(cs * ad / 128.0) / 255.0;
    if (a < 254.5 / 255.0) {
        return vec4<f32>(add, a);
    }
    return vec4<f32>(add, t.a);
}

// Into the scene: the colour added (the pipeline's blend, clamped by the target), the new alpha replacing the old.
@fragment
fn fs_glow_alpha(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(src, vec2<i32>(floor(pos.xy)), 0);
}

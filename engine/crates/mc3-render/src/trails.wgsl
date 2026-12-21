// The light trails (trails.rs, city.md "Light trails"): the head points' copies into the 64 × 64 `led` target, then
// the busy trails' additive strips with the orthographic camera.

struct Trails {
    // The scene target's size.
    scene: vec4<f32>,
};

@group(0) @binding(0) var<uniform> trails: Trails;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var led: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

struct CopyOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) pixel: vec2<f32>,
    // The moved point's depth and whether the GEQUAL quad was drawn.
    @location(1) @interpolate(flat) mark: vec2<f32>,
};

// FUN_0052AFB0(head + column, row, +1, +1, x, y, x, y): one texel of `led`, a strip of 4 corners.
@vertex
fn vs_copy(@builtin(vertex_index) i: u32, @location(0) texel: vec2<f32>, @location(1) pixel: vec2<f32>, @location(2) mark: vec2<f32>) -> CopyOut {
    let c = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u));
    let t = (texel + c) / 64.0;
    var out: CopyOut;
    out.pos = vec4<f32>(t.x * 2.0 - 1.0, 1.0 - t.y * 2.0, 0.0, 1.0);
    out.pixel = pixel;
    out.mark = mark;
    return out;
}

// The frame alpha under the point after FUN_001D0EA0's quads: 0 from the first (ZTST ALWAYS, alpha 0), 0x80 from the
// second (ZTST GEQUAL, alpha 0x80) where the moved point is not behind the scene pixel. The copy (FUN_0052AFB0) has
// the whole-texel UV (x, y) on `backbuffer`, whose TEX1 is bilinear (FUN_002B9070: 0x121): the mean of the four PS2
// pixels around that corner, all under the quads. Stored as the byte / 255; RGB is masked.
@fragment
fn fs_copy(in: CopyOut) -> @location(0) vec4<f32> {
    if in.mark.y < 0.5 {
        return vec4<f32>(0.0);
    }
    var a = 0.0;
    for (var i = 0; i < 4; i++) {
        let q = clamp(in.pixel - vec2<f32>(f32(i & 1), f32(i >> 1u)), vec2<f32>(0.0), vec2<f32>(511.0, 447.0));
        let s = vec2<i32>((q + 0.5) * trails.scene.xy / vec2<f32>(512.0, 448.0));
        let d = textureLoad(depth, clamp(s, vec2<i32>(0), vec2<i32>(trails.scene.xy) - 1), 0);
        // GEQUAL on the 16-bit Z: the quad's stored value ⌊65535 · depth⌋ (zbuf.rs) against the pixel's.
        a += select(0.0, 32.0 / 255.0, floor(in.mark.x * 65535.0) <= round(d * 65535.0));
    }
    return vec4<f32>(0.0, 0.0, 0.0, a);
}

struct StripOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

// The orthographic camera (FUN_00531418: −1..1, near 0.01, far 1000): the point's stored screen position, and its stored
// depth (z) for the clipping at the two planes.
@vertex
fn vs_strip(@location(0) ndc: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) color: vec4<f32>) -> StripOut {
    return StripOut(vec4<f32>(ndc.xy, (-ndc.z - 0.01) / (1000.0 - 0.01), 1.0), uv, color);
}

// Modulate: Cs = texel × vertex colour (0x80 = 1), As = texel alpha × vertex alpha >> 7 (1.0 = 0x80 for the blend).
@fragment
fn fs_strip(in: StripOut) -> @location(0) vec4<f32> {
    let t = textureSample(led, samp, in.uv);
    return vec4<f32>(clamp(t.rgb * in.color.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), t.a * 255.0 / 128.0 * in.color.a);
}

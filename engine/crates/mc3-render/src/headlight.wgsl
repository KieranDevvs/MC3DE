// The player's headlight cone (headlight.rs, glow.md "Headlight cone").

struct Cone {
    view_proj: mat4x4<f32>,
    // xy: the scene's size; z / w: what a near face adds and a far face takes off.
    scene: vec4<f32>,
    // The light's colour bytes on a white texel.
    tint: vec4<f32>,
};

@group(0) @binding(0) var<uniform> cone: Cone;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

@vertex
fn vs_cone(@location(0) p: vec3<f32>) -> @builtin(position) vec4<f32> {
    return cone.view_proj * vec4<f32>(p, 1.0);
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_near() -> @location(0) vec4<f32> {
    return vec4<f32>(cone.scene.z);
}

// (Cd - Cs) * 127 / 128: the blend constant scales Cd.
@fragment
fn fs_far() -> @location(0) vec4<f32> {
    return vec4<f32>(cone.scene.w * 127.0 / 128.0);
}

// The 512 x 448 count into 256 x 256 at the nearest texel, x 127 >> 7.
@fragment
fn fs_mask(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = floor(floor(at.xy) * vec2<f32>(2.0, 1.75));
    let p = vec2<i32>((texel + 0.5) * cone.scene.xy / vec2<f32>(512.0, 448.0));
    let v = round(textureLoad(source, p, 0).r * 255.0);
    return vec4<f32>(floor(v * 127.0 / 128.0) / 255.0);
}

// The mask's alpha (0x80 = 128) under a frame pixel: the sprite (0, 0)..(512, 446) with UV (1, 1)..(256, 256).
fn mask(at: vec2<f32>) -> f32 {
    let p = at * vec2<f32>(512.0, 448.0) / cone.scene.xy - 0.5;
    if (p.y >= 446.0) {
        discard;
    }
    let uv = (1.0 + p * 255.0 / vec2<f32>(512.0, 446.0)) / 256.0;
    return floor(textureSampleLevel(source, samp, uv, 0.0).r * 255.0 + 0.001);
}

// Cd * As >> 7, added to Cd by the blend (the source factor is Cd).
@fragment
fn fs_lift(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(vec3<f32>(mask(at.xy) / 128.0), 0.0);
}

@fragment
fn fs_tint(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let a = floor(mask(at.xy) * 9.0 / 128.0);
    return vec4<f32>(floor(cone.tint.rgb * a / 128.0) / 255.0, 0.0);
}

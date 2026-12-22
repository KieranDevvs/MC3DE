// PC-only (PC-08): where each pixel's surface was in the last frame, for DLSS. `fs_still` reprojects the stored depth
// with the two cameras (the city, the props at rest and, by its direction alone, the sky); `fs_moving` then rewrites
// the pixels of what moved or changed shape by itself. In pixels, y down, from this frame's place to the last one's,
// both without the jitter.

struct Motion {
    // The view ray of a point of the unjittered picture at view depth 1: b0 + x bx + y by.
    b0: vec4<f32>,
    bx: vec4<f32>,
    by: vec4<f32>,
    // The last frame's camera for a point relative to this frame's eye, and for a direction of the sky.
    back: mat4x4<f32>,
    back_sky: mat4x4<f32>,
    // As the scene was drawn (jittered), for the same depth.
    drawn: mat4x4<f32>,
    // This camera and the last, each for points relative to its own eye.
    now: mat4x4<f32>,
    before: mat4x4<f32>,
    eye: vec4<f32>,
    eye_before: vec4<f32>,
    rect: vec4<f32>,
    // 1 / view depth at stored depth 0 and 1; the jitter in clip units.
    depth: vec4<f32>,
    car_dent: array<vec4<f32>, 64>,
};

@group(0) @binding(0) var<uniform> u: Motion;
@group(0) @binding(1) var depth_tex: texture_depth_2d;

struct Out {
    @location(0) motion: vec2<f32>,
    @location(1) depth: f32,
};

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn pixels(before: vec4<f32>, now: vec2<f32>) -> vec2<f32> {
    // Behind the last camera: from outside the picture, so without a history.
    if (before.w <= 1e-4) {
        return 2.0 * u.rect.zw;
    }
    return clamp((before.xy / before.w - now) * vec2<f32>(0.5, -0.5) * u.rect.zw, -2.0 * u.rect.zw, 2.0 * u.rect.zw);
}

@fragment
fn fs_still(@builtin(position) at: vec4<f32>) -> Out {
    let d = textureLoad(depth_tex, vec2<i32>(at.xy), 0);
    let uv = (at.xy - u.rect.xy) / u.rect.zw;
    let ndc = vec2<f32>(2.0 * uv.x - 1.0, 1.0 - 2.0 * uv.y) - u.depth.zw;
    let ray = u.b0.xyz + ndc.x * u.bx.xyz + ndc.y * u.by.xyz;
    var before: vec4<f32>;
    if (d >= 1.0) {
        before = u.back_sky * vec4<f32>(ray, 0.0);
    } else {
        before = u.back * vec4<f32>(ray / mix(u.depth.x, u.depth.y, d), 1.0);
    }
    return Out(pixels(before, ndc), d);
}

struct MovingIn {
    @location(0) position: vec3<f32>,
    @location(1) dent: vec4<f32>,
    @location(2) position_before: vec3<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) dented: f32,
    @location(8) b0: vec4<f32>,
    @location(9) b1: vec4<f32>,
    @location(10) b2: vec4<f32>,
    @location(11) b3: vec4<f32>,
};

struct MovingOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) now: vec4<f32>,
    @location(1) before: vec4<f32>,
};

@vertex
fn vs_moving(v: MovingIn) -> MovingOut {
    // The carpaint morph as scene.wgsl's `scene_vertex`.
    var dent = vec3<f32>(0.0);
    if (v.dent.w > 0.5 && v.dented > 0.5) {
        let zone = u32(v.dent.w - 0.5) & 15u;
        let base = (u32(v.dented - 0.5) & 15u) * 4u;
        dent = v.dent.xyz * u.car_dent[base + zone / 4u][zone % 4u];
    }
    let p = v.position + dent;
    let q = v.position_before + dent;
    var out: MovingOut;
    out.clip = u.drawn * mat4x4<f32>(v.m0, v.m1, v.m2, v.m3) * vec4<f32>(p, 1.0);
    // Relative to the eyes, so that a city's coordinates do not eat the precision.
    let now = v.m0.xyz * p.x + v.m1.xyz * p.y + v.m2.xyz * p.z + (v.m3.xyz - u.eye.xyz);
    let before = v.b0.xyz * q.x + v.b1.xyz * q.y + v.b2.xyz * q.z + (v.b3.xyz - u.eye_before.xyz);
    out.now = u.now * vec4<f32>(now, 1.0);
    out.before = u.before * vec4<f32>(before, 1.0);
    return out;
}

@fragment
fn fs_moving(in: MovingOut) -> @location(0) vec2<f32> {
    // Only where the scene kept this surface: not behind another, nor in the holes of a cut-out texture.
    let d = textureLoad(depth_tex, vec2<i32>(in.clip.xy), 0);
    if (abs(d - in.clip.z) > 1.6 / 65535.0) {
        discard;
    }
    return pixels(in.before, in.now.xy / in.now.w);
}

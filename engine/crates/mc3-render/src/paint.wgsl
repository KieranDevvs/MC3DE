// A car's `__metalflake__` this frame (customisation.md "The reflected lights"): the paint map with its reflected lights
// (FUN_002CE570: FUN_002CDE70 / FUN_002CD848 per light), and the same with the view's environment map laid over it
// (FUN_00303880) for the draw sweeps from 3 on. Colours are the GS's 0..255 integers; the frame's alpha is masked.

struct Spot {
    rect: vec4<f32>,  // xy = the quad's centre in the paint camera's −1..1, z = its half size
    color: vec4<f32>, // vertex colour bytes (0x80 = 1)
};

struct Paint {
    info: vec4<u32>, // spots, additive (`m_additivePaint`), lay the environment map over, unused
    spots: array<Spot, 16>,
};

@group(0) @binding(0) var<uniform> paint: Paint;
@group(0) @binding(1) var base_tex: texture_2d<f32>;
@group(0) @binding(2) var ramp_tex: texture_2d<f32>;
@group(0) @binding(3) var env_tex: texture_2d<f32>;

struct Out {
    @location(0) lit: vec4<f32>,
    @location(1) trim: vec4<f32>,
};

@vertex
fn vs_paint(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// The ramp's texel; its alpha is in PS2 units (0..128).
fn ramp(x: i32, y: i32) -> vec4<f32> {
    return 255.0 * textureLoad(ramp_tex, clamp(vec2<i32>(x, y), vec2<i32>(0), vec2<i32>(63)), 0);
}

@fragment
fn fs_paint(@builtin(position) at: vec4<f32>) -> Out {
    let px = vec2<i32>(at.xy);
    var c = round(255.0 * textureLoad(base_tex, px, 0).rgb);
    // The paint camera (FUN_00530F30, FUN_00531418 orthographic −1..1, x and y rows negated at 0x2CE970).
    let p = vec2<f32>(1.0 - at.x / 128.0, at.y / 128.0 - 1.0);
    for (var i = 0u; i < min(paint.info.x, 16u); i++) {
        let s = paint.spots[i];
        let uv = (s.rect.xy + s.rect.z - p) / (2.0 * s.rect.z);
        if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
            continue;
        }
        let t = uv * 64.0 - 0.5;
        let k = vec2<i32>(floor(t));
        let f = t - floor(t);
        let texel = mix(mix(ramp(k.x, k.y), ramp(k.x + 1, k.y), f.x), mix(ramp(k.x, k.y + 1), ramp(k.x + 1, k.y + 1), f.x), f.y);
        let src = min(texel * s.color / 128.0, vec4<f32>(255.0));
        let a = src.a / 128.0;
        c = floor(clamp(select((src.rgb - c) * a + c, src.rgb * a + c, paint.info.y != 0u), vec3<f32>(0.0), vec3<f32>(255.0)));
    }
    var out: Out;
    out.lit = vec4<f32>(c / 255.0, 1.0);
    if (paint.info.z != 0u) {
        // FUN_00303880: four quads over the camera's square, UV (X + 1, Y + 1) / 2, vertex colour 0x7F, alpha
        // DAT_00616354 (0.12) at the centre and DAT_00616350 (0.4) at the eight outer vertices, each quad split between
        // its two mid-edge vertices, so the alpha runs with |X| + |Y| up to 1.
        let e = textureLoad(env_tex, vec2<i32>(255 - px.x, px.y), 0);
        let src = floor(255.0 * e.rgb * 127.0 / 128.0);
        // The map's alpha: 1 = 0x80 (`env_alpha`).
        let vertex = floor(mix(15.0, 51.0, min(abs(p.x) + abs(p.y), 1.0)));
        let a = floor(floor(128.0 * e.a + 0.5) * vertex / 128.0) / 128.0;
        c = floor(clamp((src - c) * a + c, vec3<f32>(0.0), vec3<f32>(255.0)));
    }
    out.trim = vec4<f32>(c / 255.0, 1.0);
    return out;
}

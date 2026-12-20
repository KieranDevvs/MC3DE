// 2D layer (R-24): textured, tinted quads in pixel coordinates (origin top-left), alpha blended over the frame.
// Each quad may carry a mask texture (with its own UVs): masked quads emulate the GS frame-alpha masking the HUD
// uses (e.g. the local map: the mask is written to frame alpha, then drawn with ALPHA_1 mode 9 = (Cs - Cd)·Ad + Cd).
// mode 0: alpha = tex.a · color.a · mask.a; mode 1 ("destination alpha"): alpha = mask.a, the texture's alpha is
// ignored as mode 9 ignores source alpha; mode 2 (the additive pipeline, GS 0x58 = Cs · Ad + Cd): weight = mask.a.
// Mask UVs outside 0..1 give alpha 0 (outside the written mask).

struct Screen {
    size: vec2<f32>,
    // Half a GS pixel, in target pixels.
    half_gs: vec2<f32>,
};

@group(0) @binding(0) var<uniform> screen: Screen;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;
@group(2) @binding(0) var mask_tex: texture_2d<f32>;
@group(2) @binding(1) var mask_samp: sampler;

struct VIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) mask_uv: vec2<f32>,
    @location(4) mode: f32,
    @location(5) gs: vec2<f32>,
};

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) mask_uv: vec2<f32>,
    @location(3) mode: f32,
    @location(4) gs: vec2<f32>,
};

@vertex
fn vs_ui(v: VIn) -> VOut {
    var o: VOut;
    o.pos = vec4<f32>(v.pos.x / screen.size.x * 2.0 - 1.0, 1.0 - v.pos.y / screen.size.y * 2.0, 0.0, 1.0);
    o.uv = v.uv;
    o.color = v.color;
    o.mask_uv = v.mask_uv;
    o.mode = v.mode;
    o.gs = v.gs;
    return o;
}

// A bilinear texture as the GS samples it: a GS pixel takes the texture coordinate at its whole position, half a GS
// pixel before its centre, and the filter's weights are the fraction's top 4 bits (PCSX2's GSDrawScanline: u - half a
// texel, >> 12).
fn gs_uv(uv: vec2<f32>, size: vec2<f32>) -> vec2<f32> {
    let at = (uv - dpdx(uv) * screen.half_gs.x - dpdy(uv) * screen.half_gs.y) * size - 0.5;
    // 1/256 of a texel keeps whole positions from rounding down a step.
    return (floor(at * 16.0 + 0.0625) / 16.0 + 0.5) / size;
}

@fragment
fn fs_ui(v: VOut) -> @location(0) vec4<f32> {
    let uv = mix(v.uv, gs_uv(v.uv, vec2<f32>(textureDimensions(tex))), v.gs.x);
    let mask_uv = mix(v.mask_uv, gs_uv(v.mask_uv, vec2<f32>(textureDimensions(mask_tex))), v.gs.y);
    let c = textureSample(tex, samp, uv) * v.color;
    var m = textureSample(mask_tex, mask_samp, mask_uv).a;
    if (any(v.mask_uv < vec2<f32>(0.0)) || any(v.mask_uv > vec2<f32>(1.0))) {
        m = 0.0;
    }
    if (v.mode > 1.5) {
        // GS 0x58: Cs · Ad + Cd (the pipeline adds src · alpha to the frame).
        return vec4<f32>(c.rgb, m);
    }
    if (v.mode > 0.5) {
        return vec4<f32>(c.rgb, m);
    }
    return vec4<f32>(c.rgb, c.a * m);
}

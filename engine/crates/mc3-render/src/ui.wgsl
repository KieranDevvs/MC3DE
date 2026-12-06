// 2D layer (R-24): textured, tinted quads in pixel coordinates (origin top-left), alpha blended over the frame.
// Each quad may carry a mask texture (with its own UVs): masked quads emulate the GS frame-alpha masking the HUD
// uses (e.g. the local map: the mask is written to frame alpha, then drawn with ALPHA_1 mode 9 = (Cs - Cd)·Ad + Cd).
// mode 0: alpha = tex.a · color.a · mask.a; mode 1 ("destination alpha"): alpha = mask.a, the texture's alpha is
// ignored as mode 9 ignores source alpha; mode 2 (the additive pipeline, GS 0x58 = Cs · Ad + Cd): weight = mask.a.
// Mask UVs outside 0..1 give alpha 0 (outside the written mask).

struct Screen {
    size: vec2<f32>,
    _pad: vec2<f32>,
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
};

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) mask_uv: vec2<f32>,
    @location(3) mode: f32,
};

@vertex
fn vs_ui(v: VIn) -> VOut {
    var o: VOut;
    o.pos = vec4<f32>(v.pos.x / screen.size.x * 2.0 - 1.0, 1.0 - v.pos.y / screen.size.y * 2.0, 0.0, 1.0);
    o.uv = v.uv;
    o.color = v.color;
    o.mask_uv = v.mask_uv;
    o.mode = v.mode;
    return o;
}

@fragment
fn fs_ui(v: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, v.uv) * v.color;
    var m = textureSample(mask_tex, mask_samp, v.mask_uv).a;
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

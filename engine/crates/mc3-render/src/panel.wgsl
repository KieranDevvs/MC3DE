// The front end's menu panel on its quad in the world (panel.rs, FUN_00203F78): the picture times the vertex colour
// 0x7F / 0x80, added to the frame. The positions come in clip space.

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

@vertex
fn vs_panel(@location(0) pos: vec4<f32>, @location(1) uv: vec2<f32>) -> VOut {
    var o: VOut;
    o.pos = pos;
    o.uv = uv;
    return o;
}

@fragment
fn fs_panel(v: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(tex, samp, v.uv).rgb * 0.9921875, 1.0);
}

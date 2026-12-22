//! PC-only picture options (R-22, PC-03), all off by default: ambient occlusion and road reflections, drawn over the
//! finished scene and cars before the game's own frame-buffer glow (so its lamps, trails, sun, HUD and arrow are not
//! touched), and bloom and sharpening in the post pass. The PS2 has none of them; the PS2 look leaves them out.
//!
//! Both scene effects read the frame's 16-bit depth. The occlusion darkens where nearby surfaces rise above a pixel's
//! own; the reflections mirror what is on screen in level ground (a surface whose normal points up), stronger in rain.

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, DVec4, Mat4, Vec3};

/// The options as the renderer takes them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Enhance {
    /// 0 off, 1 at half resolution, 2 at full resolution with more samples.
    pub ambient_occlusion: u8,
    /// 0 off, 1 at half resolution, 2 at full resolution with more steps.
    pub reflections: u8,
    /// 0 off, 1 subtle, 2 strong.
    pub bloom: u8,
    /// 0 (off)..1.
    pub sharpening: f32,
}

impl Enhance {
    pub(crate) fn scene(&self) -> bool {
        0 < self.ambient_occlusion || 0 < self.reflections
    }

    /// The bloom's weight in the post pass (its levels are summed).
    pub(crate) fn bloom_weight(&self) -> f32 {
        [0.0, 0.12, 0.25][usize::from(self.bloom.min(2))]
    }
}

const LINEAR: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
const OCCLUSION: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The bloom's levels, each half the size of the one before.
const LEVELS: usize = 6;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    b0: [f32; 4],
    bx: [f32; 4],
    by: [f32; 4],
    proj: [[f32; 4]; 4],
    rect: [f32; 4],
    depth: [f32; 4],
    amount: [f32; 4],
}

impl Uniform {
    /// For the view drawn with `view_proj` (as drawn: `zbuf::frame_depth`) from `eye` into `rect` (pixels).
    fn new(view_proj: Mat4, eye: Vec3, rect: [f32; 4], options: &Enhance, wet: bool) -> Uniform {
        // About the camera, so that a city's coordinates do not eat the precision.
        let proj = view_proj.as_dmat4() * DMat4::from_translation(eye.as_dvec3());
        let inv = proj.inverse();
        // The inverse of clip / w is position / w: xyz the position at view depth 1, w its reciprocal depth.
        let at = |x: f64, y: f64, d: f64| inv * DVec4::new(x, y, d, 1.0);
        let ray = |x, y| -> DVec3 { at(x, y, 0.5).truncate() };
        let b0 = ray(0.0, 0.0);
        let (bx, by) = (ray(1.0, 0.0) - b0, ray(0.0, 1.0) - b0);
        let (near, far) = (at(0.0, 0.0, 0.0).w, at(0.0, 0.0, 1.0).w);
        let row = |v: DVec3| v.as_vec3().extend(0.0).to_array();
        Uniform {
            b0: row(b0),
            bx: row(bx),
            by: row(by),
            proj: proj.as_mat4().to_cols_array_2d(),
            rect,
            depth: [near as f32, far as f32, ((near - far).abs() / 65535.0) as f32, (2.0 * by.length()) as f32 / rect[3].max(1.0)],
            amount: [
                [0.0, 12.0, 24.0][usize::from(options.ambient_occlusion.min(2))],
                [0.0, 24.0, 56.0][usize::from(options.reflections.min(2))],
                if wet { 0.75 } else { 0.3 },
                (1.0 / far) as f32,
            ],
        }
    }
}

pub(crate) struct EnhancePipelines {
    depth_layout: wgpu::BindGroupLayout,
    layout: wgpu::BindGroupLayout,
    linear: wgpu::RenderPipeline,
    occlusion: wgpu::RenderPipeline,
    reflect: wgpu::RenderPipeline,
    /// [x, y] for the occlusion, then for the reflections.
    blur: [[wgpu::RenderPipeline; 2]; 2],
    composite: wgpu::RenderPipeline,
    bright: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// A black texel where a pass has no texture to read.
    pub black: wgpu::TextureView,
}

/// One effect's two targets (the result ends in the first) and the groups reading each.
struct Pair {
    views: [wgpu::TextureView; 2],
    groups: [wgpu::BindGroup; 2],
}

struct SceneTargets {
    buffer: wgpu::Buffer,
    linear: wgpu::TextureView,
    depth_group: wgpu::BindGroup,
    /// The frame and the linear depth.
    scene_group: wgpu::BindGroup,
    occlusion: Option<Pair>,
    reflections: Option<Pair>,
    composite_group: wgpu::BindGroup,
}

pub(crate) struct EnhanceTargets {
    size: (u32, u32),
    scene: Option<SceneTargets>,
    /// The levels, with the group reading each; `source` reads the frame.
    bloom: Option<(wgpu::BindGroup, Vec<(wgpu::TextureView, wgpu::BindGroup)>)>,
}

impl EnhanceTargets {
    /// What the post pass adds.
    pub fn bloom(&self) -> Option<&wgpu::TextureView> {
        self.bloom.as_ref().map(|(_, levels)| &levels[0].0)
    }
}

fn target(device: &wgpu::Device, label: &str, (width, height): (u32, u32), format: wgpu::TextureFormat) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn full(encoder: &mut wgpu::CommandEncoder, label: &str, view: &wgpu::TextureView, keep: bool, viewport: Option<[f32; 4]>, pipeline: &wgpu::RenderPipeline, group: &wgpu::BindGroup) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: if keep { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) }, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some([x, y, w, h]) = viewport {
        pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}

impl EnhancePipelines {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, color_format: wgpu::TextureFormat, samples: u32) -> EnhancePipelines {
        // The depth binding is multisampled with the scene's samples (its sample 0 is read).
        let src = include_str!("enhance.wgsl");
        let src = if 1 < samples { src.replace("texture_depth_2d", "texture_depth_multisampled_2d") } else { src.to_string() };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("enhance.wgsl"), source: wgpu::ShaderSource::Wgsl(src.into()) });
        let uniform = super::uniform_entry(0, wgpu::ShaderStages::FRAGMENT);
        let texture = |binding, sample_type, multisampled| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled },
            count: None,
        };
        let float = |filterable| wgpu::TextureSampleType::Float { filterable };
        let depth_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("enhance depth"), entries: &[uniform, texture(1, wgpu::TextureSampleType::Depth, 1 < samples)] });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("enhance"),
            entries: &[
                uniform,
                texture(2, float(true), false),
                texture(3, float(false), false),
                texture(4, float(true), false),
                wgpu::BindGroupLayoutEntry { binding: 5, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let make = |entry: &str, layout: &wgpu::BindGroupLayout, format, blend: Option<wgpu::BlendState>, over_scene: bool| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(entry), bind_group_layouts: &[Some(layout)], immediate_size: 0 });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: over_scene.then(|| wgpu::DepthStencilState { format: super::DEPTH_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState { count: if over_scene { samples } else { 1 }, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    // The frame's alpha is the glow's weight (glow.md "Frame alpha"): the composite leaves it.
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: if over_scene { wgpu::ColorWrites::COLOR } else { wgpu::ColorWrites::ALL } })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::BlendFactor as F;
        let blend = |dst| Some(wgpu::BlendState { color: wgpu::BlendComponent { src_factor: F::One, dst_factor: dst, operation: wgpu::BlendOperation::Add }, alpha: wgpu::BlendComponent::REPLACE });
        EnhancePipelines {
            linear: make("fs_linear", &depth_layout, LINEAR, None, false),
            occlusion: make("fs_ao", &layout, OCCLUSION, None, false),
            reflect: make("fs_reflect", &layout, LIGHT, None, false),
            blur: [(OCCLUSION, ["fs_blur_x", "fs_blur_y"]), (LIGHT, ["fs_spread_x", "fs_spread_y"])].map(|(f, axes)| axes.map(|e| make(e, &layout, f, None, false))),
            composite: make("fs_composite", &layout, color_format, blend(F::SrcAlpha), true),
            bright: make("fs_bright", &layout, LIGHT, None, false),
            down: make("fs_down", &layout, LIGHT, None, false),
            up: make("fs_up", &layout, LIGHT, blend(F::One), false),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            black: super::texture(device, queue, 1, 1, &[0, 0, 0, 255]).1,
            depth_layout,
            layout,
        }
    }

    /// `picture` and its size: what the post pass reads, the scene itself or DLSS's output.
    pub fn targets(&self, device: &wgpu::Device, options: &Enhance, scene: &wgpu::TextureView, depth: &wgpu::TextureView, size: (u32, u32), (picture, picture_size): (&wgpu::TextureView, (u32, u32))) -> EnhanceTargets {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("enhance"), size: std::mem::size_of::<Uniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = |color: &wgpu::TextureView, linear: &wgpu::TextureView, input: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("enhance"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(color) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(linear) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(input) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            })
        };
        let bloom = (0 < options.bloom).then(|| {
            let mut s = picture_size;
            let levels = (0..LEVELS)
                .map(|_| {
                    s = (s.0.div_ceil(2), s.1.div_ceil(2));
                    let v = target(device, "bloom", s, LIGHT);
                    let g = group(&v, &self.black, &self.black);
                    (v, g)
                })
                .collect();
            (group(picture, &self.black, &self.black), levels)
        });
        let scene = options.scene().then(|| {
            let linear = target(device, "view depth", size, LINEAR);
            let pair = |label, quality: u8, format| {
                (0 < quality).then(|| {
                    let s = if quality == 1 { (size.0.div_ceil(2), size.1.div_ceil(2)) } else { size };
                    let views = [target(device, label, s, format), target(device, label, s, format)];
                    let groups = [group(&self.black, &linear, &views[0]), group(&self.black, &linear, &views[1])];
                    Pair { views, groups }
                })
            };
            let occlusion = pair("ambient occlusion", options.ambient_occlusion, OCCLUSION);
            let reflections = pair("reflections", options.reflections, LIGHT);
            let first = |p: &Option<Pair>| p.as_ref().map_or(self.black.clone(), |p| p.views[0].clone());
            SceneTargets {
                depth_group: device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("enhance depth"),
                    layout: &self.depth_layout,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) }],
                }),
                scene_group: group(scene, &linear, &self.black),
                composite_group: group(&first(&reflections), &linear, &first(&occlusion)),
                buffer: buffer.clone(),
                linear,
                occlusion,
                reflections,
            }
        });
        EnhanceTargets { size, scene, bloom }
    }

    /// The occlusion and the reflections of one view, between two parts of the scene pass.
    #[allow(clippy::too_many_arguments)]
    pub fn run(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, t: &EnhanceTargets, options: &Enhance, view_proj: Mat4, eye: Vec3, viewport: Option<[f32; 4]>, wet: bool) {
        let Some(s) = &t.scene else { return };
        let rect = viewport.unwrap_or([0.0, 0.0, t.size.0 as f32, t.size.1 as f32]);
        queue.write_buffer(&s.buffer, 0, bytemuck::bytes_of(&Uniform::new(view_proj, eye, rect, options, wet)));
        full(encoder, "view depth", &s.linear, false, None, &self.linear, &s.depth_group);
        for (pair, pipeline, blur) in [(&s.occlusion, &self.occlusion, &self.blur[0]), (&s.reflections, &self.reflect, &self.blur[1])] {
            let Some(p) = pair else { continue };
            full(encoder, "enhance", &p.views[0], false, None, pipeline, &s.scene_group);
            full(encoder, "enhance blur x", &p.views[1], false, None, &blur[0], &p.groups[0]);
            full(encoder, "enhance blur y", &p.views[0], false, None, &blur[1], &p.groups[1]);
        }
    }

    /// Both over the frame, in the resumed scene pass.
    pub fn composite(&self, pass: &mut wgpu::RenderPass<'_>, t: &EnhanceTargets) {
        let Some(s) = &t.scene else { return };
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, &s.composite_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The bloom's levels from the finished frame.
    pub fn run_bloom(&self, encoder: &mut wgpu::CommandEncoder, t: &EnhanceTargets) {
        let Some((source, levels)) = &t.bloom else { return };
        full(encoder, "bloom bright", &levels[0].0, false, None, &self.bright, source);
        for i in 1..levels.len() {
            full(encoder, "bloom down", &levels[i].0, false, None, &self.down, &levels[i - 1].1);
        }
        // The first level gives way to the ones below it: light spreads around what is bright, not over it.
        for i in (1..levels.len()).rev() {
            full(encoder, "bloom up", &levels[i - 1].0, 1 < i, None, &self.up, &levels[i].1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rays and the depth terms give a point back from its pixel and stored depth.
    #[test]
    fn positions_come_back_from_the_depth() {
        let eye = Vec3::new(812.0, 14.0, -1903.0);
        let vp = Mat4::perspective_rh(1.1, 16.0 / 9.0, 0.5, 1600.0) * Mat4::look_at_rh(eye, eye + Vec3::new(3.0, -0.4, 2.0), Vec3::Y);
        let u = Uniform::new(vp, eye, [0.0, 0.0, 1280.0, 720.0], &Enhance { ambient_occlusion: 1, ..Default::default() }, false);
        let point = eye + Vec3::new(31.0, -5.0, 14.0);
        let c = vp * point.extend(1.0);
        let (x, y, d) = (c.x / c.w, c.y / c.w, c.z / c.w);
        let w = 1.0 / (u.depth[0] + (u.depth[1] - u.depth[0]) * d);
        assert!((w - c.w).abs() < 0.05, "{w} {}", c.w);
        let got = Vec3::from_slice(&u.b0) + x * Vec3::from_slice(&u.bx) + y * Vec3::from_slice(&u.by);
        assert!((got * c.w - (point - eye)).length() < 0.05, "{got}");
        // The near and far planes, and a pixel's height at a metre.
        assert!((1.0 / u.depth[0] - 0.5).abs() < 1e-3 && (u.amount[3] - 1600.0).abs() < 20.0);
        assert!((u.depth[3] - 2.0 * (0.55f32).tan() / 720.0).abs() < 1e-5);
    }

    #[test]
    fn everything_is_off_by_default() {
        let e = Enhance::default();
        assert!(!e.scene() && e.bloom_weight() == 0.0 && e.sharpening == 0.0);
    }
}

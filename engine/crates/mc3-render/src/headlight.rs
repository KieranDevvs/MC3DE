//! The player's headlight cone (glow.md "Headlight cone", GU-193): the renderer in slot 13 (FUN_001D6478, pass 0x80,
//! between the colour filter and the sense of speed) lights what stands inside the car's beam:
//!
//! - **Count** (FUN_001D8698, target DAT_006146C4, 512 × 448, cleared): every layer's cones, the faces toward the camera
//!   added and then the faces away taken off again, both tested against the scene's depth. What is left on a pixel is
//!   how many cones hold its surface. ALPHA is Cs · 127 >> 7 + Cd for the first and (Cd − Cs) · 127 >> 7 for the second.
//! - **Mask** (FUN_001D7BA0): the count's green, taken at the nearest texel into 256 × 256 (× 127 >> 7, the sprite's
//!   halved white) and moved to the alpha of a white texture by a 16-bit copy shifted 8 texels.
//! - **Frame**: with As the mask, bilinear: Cd · As >> 7 + Cd (vertex alpha 0x80), then Cs · As >> 7 + Cd with the light's
//!   colour and vertex alpha ((17 & 0xFF) + 1) >> 1 = 9. Colour only.
//!
//! The cars of pass 0x100 come later, so the beam falls on the road, the city and the traffic, never on a racer's body.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// The mask's size.
const MASK: u32 = 256;
const COUNT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// One frame's cone.
#[derive(Clone, Debug, PartialEq)]
pub struct HeadlightCone {
    /// Each layer's triangles in the world, wound counter-clockwise seen from outside.
    pub layers: Vec<Vec<[Vec3; 3]>>,
    /// The base colour's green (DAT_70000080 bits 8..15): 11, more with fewer layers.
    pub intensity: u8,
    /// The light's colour (DAT_0069E378 / DAT_0069E388).
    pub color: [f32; 3],
}

/// The green byte a cone's face draws: the base colour halved for the GS, × the white texture.
pub fn face_green(intensity: u8) -> u32 {
    ((intensity as u32 >> 1) * 255) >> 7
}

/// What the second sprite adds at a full mask (0x80), before its × 9 >> 7: the colour byte halved, × the white texture.
pub fn tint_byte(c: f32) -> u32 {
    ((((c * 255.0) as u32 & 0xFF) >> 1) * 255) >> 7
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ConeUniform {
    view_proj: [[f32; 4]; 4],
    /// The scene's size; the green a near face adds and a far face takes off, of 255.
    scene: [f32; 4],
    /// `tint_byte` of the colour.
    tint: [f32; 4],
}

pub(crate) struct ConePipelines {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    near: wgpu::RenderPipeline,
    far: wgpu::RenderPipeline,
    mask: wgpu::RenderPipeline,
    lift: wgpu::RenderPipeline,
    tint: wgpu::RenderPipeline,
    samples: u32,
}

pub(crate) struct ConeTargets {
    buffer: wgpu::Buffer,
    size: (u32, u32),
    count_msaa: Option<wgpu::TextureView>,
    count: wgpu::TextureView,
    mask: wgpu::TextureView,
    /// [0] reading the count, [1] the mask.
    groups: [wgpu::BindGroup; 2],
}

/// The vertices of a frame's cone and each layer's range.
pub(crate) struct ConeDraw {
    vertices: wgpu::Buffer,
    layers: Vec<std::ops::Range<u32>>,
    intensity: u8,
    color: [f32; 3],
}

impl ConeDraw {
    pub fn new(device: &wgpu::Device, cone: &HeadlightCone) -> Option<ConeDraw> {
        use wgpu::util::DeviceExt;
        let mut data: Vec<[f32; 3]> = Vec::new();
        let layers = cone
            .layers
            .iter()
            .map(|l| {
                let start = data.len() as u32;
                data.extend(l.iter().flatten().map(|v| v.to_array()));
                start..data.len() as u32
            })
            .collect();
        (!data.is_empty()).then(|| ConeDraw {
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("headlight cone"), contents: bytemuck::cast_slice(&data), usage: wgpu::BufferUsages::VERTEX }),
            layers,
            intensity: cone.intensity,
            color: cone.color,
        })
    }
}

impl ConePipelines {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat, samples: u32) -> ConePipelines {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("headlight.wgsl"), source: wgpu::ShaderSource::Wgsl(include_str!("headlight.wgsl").into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("headlight cone"),
            entries: &[
                super::uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("headlight cone"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let blend = |src, dst, operation| Some(wgpu::BlendState { color: wgpu::BlendComponent { src_factor: src, dst_factor: dst, operation }, alpha: wgpu::BlendComponent::REPLACE });
        let make = |label: &str, vs: &str, fs: &str, format, blend, depth: Option<wgpu::CompareFunction>, cull, count| {
            let faces = [Some(wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3] })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: if vs == "vs_cone" { &faces } else { &[] } },
                primitive: wgpu::PrimitiveState { cull_mode: cull, ..Default::default() },
                depth_stencil: depth.map(|compare| wgpu::DepthStencilState { format: super::DEPTH_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(compare), stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState { count, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::COLOR })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::{BlendFactor as F, BlendOperation as Op, CompareFunction as C, Face};
        ConePipelines {
            near: make("cone-near", "vs_cone", "fs_near", COUNT_FORMAT, blend(F::One, F::One, Op::Add), Some(C::LessEqual), Some(Face::Back), samples),
            far: make("cone-far", "vs_cone", "fs_far", COUNT_FORMAT, blend(F::One, F::Constant, Op::ReverseSubtract), Some(C::LessEqual), Some(Face::Front), samples),
            mask: make("cone-mask", "vs_full", "fs_mask", COUNT_FORMAT, None, None, None, 1),
            lift: make("cone-lift", "vs_full", "fs_lift", color_format, blend(F::Dst, F::One, Op::Add), Some(C::Always), None, samples),
            tint: make("cone-tint", "vs_full", "fs_tint", color_format, blend(F::One, F::One, Op::Add), Some(C::Always), None, samples),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            layout,
            samples,
        }
    }

    pub fn targets(&self, device: &wgpu::Device, size: (u32, u32)) -> ConeTargets {
        let texture = |label: &str, (width, height): (u32, u32), sample_count: u32| {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | if sample_count == 1 { wgpu::TextureUsages::TEXTURE_BINDING } else { wgpu::TextureUsages::empty() };
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format: COUNT_FORMAT,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let count_msaa = (1 < self.samples).then(|| texture("cone count (samples)", size, self.samples));
        let (count, mask) = (texture("cone count", size, 1), texture("cone mask", (MASK, MASK), 1));
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("headlight cone"), size: std::mem::size_of::<ConeUniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let groups = [&count, &mask].map(|view| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("headlight cone"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            })
        });
        ConeTargets { buffer, size, count_msaa, count, mask, groups }
    }

    /// The count over the scene's depth and the mask; between two parts of the scene pass.
    pub fn run(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, t: &ConeTargets, draw: &ConeDraw, depth: &wgpu::TextureView, view_proj: &Mat4) {
        let green = face_green(draw.intensity);
        let [r, g, b] = draw.color.map(|c| tint_byte(c) as f32);
        let u = ConeUniform { view_proj: view_proj.to_cols_array_2d(), scene: [t.size.0 as f32, t.size.1 as f32, ((green * 127) >> 7) as f32 / 255.0, green as f32 / 255.0], tint: [r, g, b, 0.0] };
        queue.write_buffer(&t.buffer, 0, bytemuck::bytes_of(&u));
        let color = |view, resolve_target| {
            Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cone count"),
                color_attachments: &[t.count_msaa.as_ref().map_or(color(&t.count, None), |m| color(m, Some(&t.count)))],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }), stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            // The mask is no attachment here, so its group serves the faces, which only read the uniform.
            pass.set_bind_group(0, &t.groups[1], &[]);
            pass.set_vertex_buffer(0, draw.vertices.slice(..));
            let k = 127.0 / 128.0;
            pass.set_blend_constant(wgpu::Color { r: k, g: k, b: k, a: k });
            for layer in &draw.layers {
                for p in [&self.near, &self.far] {
                    pass.set_pipeline(p);
                    pass.draw(layer.clone(), 0..1);
                }
            }
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cone mask"),
            color_attachments: &[color(&t.mask, None)],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.mask);
        pass.set_bind_group(0, &t.groups[0], &[]);
        pass.draw(0..3, 0..1);
    }

    /// The two sprites over the frame, in the resumed scene pass.
    pub fn composite(&self, pass: &mut wgpu::RenderPass<'_>, t: &ConeTargets) {
        pass.set_bind_group(0, &t.groups[1], &[]);
        for p in [&self.lift, &self.tint] {
            pass.set_pipeline(p);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values in a PCSX2 (software) save of a San Diego race: the count's green goes up in steps of 8, 128 with both
    /// cones of all eight layers.
    #[test]
    fn a_layer_adds_eight() {
        assert_eq!((face_green(11), face_green(11) * 127 >> 7), (9, 8));
        // Four layers at 11 · 1.7 and two at 11 · 3.2 reach the same total.
        assert_eq!((face_green(18) * 127 >> 7, face_green(35) * 127 >> 7), (16, 32));
        assert_eq!([1.0, 0.9, 0.6].map(tint_byte), [253, 227, 151]);
    }
}

//! The light trails' draw (FUN_001D0420 at 0x511D08, city.md "Light trails", W-04): with one local player, after the
//! sparks and before the sun. The pool's 64 × 64 `led` target (pool +0x38) holds one row per trail (row 2 · i) and
//! one column per ring point: each new head point copies the frame's alpha under it into its texel, after two
//! alpha-only quads at the point (moved 1 m toward the camera) marked it 0x80 where it is in front of the scene
//! (FUN_001D0EA0); each busy trail is then one additive triangle strip with the orthographic camera, its texels the
//! strip's alpha, so a streak is only drawn over the samples where the light was visible (FUN_001D0878).
//!
//! The port tests the mark against the scene's depth in the copy pass (`trails.wgsl`): the quads face the camera, so
//! their depth at the point's pixels is the moved point's own, compared as the GS's GEQUAL on the frame's 16-bit Z
//! ([`marked`], GU-181).

use bytemuck::{Pod, Zeroable};

/// The `led` target's size (FUN_001CFD88: texture dictionary vt+0x14(`led`, 3, 64, 64, 0x20)).
pub const LED_SIZE: u32 = 64;
/// The ring points of a trail (FUN_001D0638: +0x34 = 32), so the strip's vertex count is 64.
pub const POINTS: usize = 32;
/// The pool's trails (FUN_001CFD88: 32 of 0x220 bytes from +0x60).
pub const TRAILS: usize = 32;
/// The most new samples one frame copies: each trail's queue holds +0x34 − 1 points (FUN_001D0E48).
pub const MAX_SAMPLES: usize = TRAILS * (POINTS - 1);

/// One new head point's copy: its texel in `led` (head + column, row), the PS2 frame pixel under it (FUN_001D0EA0:
/// x = int((ndc x / 2 + ½) · 512), y = int((1 − (ndc y / 2 + ½)) · 448)), the moved point's depth in the port's
/// projection, and whether the second (ZTST GEQUAL) quad was drawn (not for a clipped point).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub texel: [u32; 2],
    pub pixel: [i32; 2],
    pub depth: f32,
    pub marked: bool,
}

/// Whether the second (ZTST GEQUAL) quad at engine depth `depth` writes over a frame pixel whose depth buffer holds
/// `stored` (`zbuf`): its Z ⌊65535 · (1 − depth)⌋ is at least the pixel's 65534 − stored, i.e. ⌊65535 · depth⌋ ≤
/// stored (trails.wgsl `fs_copy`).
pub fn marked(depth: f32, stored: u32) -> bool {
    (depth * 65535.0).floor() <= stored as f32
}

/// A strip vertex: the orthographic camera's −1..1 position and the z it clips (seen between −0.01 and −1000), the `led` UV and the vertex colour (PS2 scale, 0x80 = 1).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct StripVertex {
    pub ndc: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// One frame's draw: the target's first-time clear (pool +0x34), the copies in order, then the busy trails' strips
/// (2 · 32 vertices each).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrailDraw {
    pub clear: bool,
    pub samples: Vec<Sample>,
    pub strips: Vec<[StripVertex; 2 * POINTS]>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SampleInstance {
    texel: [f32; 2],
    pixel: [f32; 2],
    mark: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TrailUniform {
    scene: [f32; 4],
}

/// The pipelines, the `led` target and the strips' buffers.
pub(crate) struct TrailPipelines {
    copy_layout: wgpu::BindGroupLayout,
    copy: wgpu::RenderPipeline,
    strip: wgpu::RenderPipeline,
    led: wgpu::TextureView,
    strip_group: wgpu::BindGroup,
    samples: wgpu::Buffer,
    vertices: wgpu::Buffer,
}

/// The copy pass's group for a scene target (its depth) and its uniform.
pub(crate) struct TrailTargets {
    size: (u32, u32),
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl TrailPipelines {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat, samples: u32) -> TrailPipelines {
        // The depth binding is multisampled with the scene's samples (its sample 0 is read).
        let src = include_str!("trails.wgsl");
        let src = if 1 < samples { src.replace("texture_depth_2d", "texture_depth_multisampled_2d") } else { src.to_string() };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("trails.wgsl"), source: wgpu::ShaderSource::Wgsl(src.into()) });
        let copy_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("trails copy"),
            entries: &[
                super::uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: 1 < samples },
                    count: None,
                },
            ],
        });
        let strip_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("trails strip"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let copy_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("trails copy"), bind_group_layouts: &[Some(&copy_layout)], immediate_size: 0 });
        let strip_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("trails strip"), bind_group_layouts: &[Some(&strip_layout)], immediate_size: 0 });
        let strip_primitive = wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() };
        // The copy: FBMSK alpha only (FUN_0052EF40(0, 1)), blend 0xE (overwrite).
        let copy = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("trails-copy"),
            layout: Some(&copy_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_copy"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SampleInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2],
                })],
            },
            primitive: strip_primitive,
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_copy"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALPHA })],
            }),
            multiview_mask: None,
            cache: None,
        });
        // The strip (FUN_001D0878): additive (FUN_0052ECB8(2): Cs·As + Cd), ZTST ALWAYS (FUN_0052EC98(1)), no z write
        // (FUN_0052EE80(0)), no fog (FUN_0052E8A0(0)), the frame alpha kept (FUN_0052EF40(1, 0) from the copies).
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let strip = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("trails-strip"),
            layout: Some(&strip_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_strip"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<StripVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4],
                })],
            },
            primitive: strip_primitive,
            depth_stencil: Some(wgpu::DepthStencilState {
                format: super::DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_strip"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: Some(additive), write_mask: wgpu::ColorWrites::COLOR })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let led = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("led"),
                size: wgpu::Extent3d { width: LED_SIZE, height: LED_SIZE, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        // The target class FUN_002B9070 (texture dictionary vt+0x14 FUN_002B9CC8): TEX1 0x121 (bilinear), CLAMP 0
        // (repeat), so the first row's strip reaches the never-written last row.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::Repeat, mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let strip_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("trails strip"),
            layout: &strip_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&led) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let samples_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("trails samples"),
            size: (MAX_SAMPLES * std::mem::size_of::<SampleInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("trails strips"),
            size: (TRAILS * 2 * POINTS * std::mem::size_of::<StripVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        TrailPipelines { copy_layout, copy, strip, led, strip_group, samples: samples_buffer, vertices }
    }

    pub fn targets(&self, device: &wgpu::Device, depth: &wgpu::TextureView, size: (u32, u32)) -> TrailTargets {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("trails"), size: std::mem::size_of::<TrailUniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("trails copy"),
            layout: &self.copy_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
            ],
        });
        TrailTargets { size, buffer, group }
    }

    /// The copies into `led` (cleared first the first time: FUN_001D0420's sprite of the white texture with colour
    /// 0x00FFFFFF, halved: RGB 0xFE, alpha 0), outside the scene pass.
    pub fn copy(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, t: &TrailTargets, d: &TrailDraw) {
        let n = d.samples.len().min(MAX_SAMPLES);
        if n == 0 && !d.clear {
            return;
        }
        queue.write_buffer(&t.buffer, 0, bytemuck::bytes_of(&TrailUniform { scene: [t.size.0 as f32, t.size.1 as f32, 0.0, 0.0] }));
        let instances: Vec<SampleInstance> = d.samples[..n]
            .iter()
            .map(|s| SampleInstance {
                texel: [s.texel[0] as f32, s.texel[1] as f32],
                pixel: [s.pixel[0] as f32, s.pixel[1] as f32],
                mark: [s.depth, if s.marked { 1.0 } else { 0.0 }],
            })
            .collect();
        if 0 < n {
            queue.write_buffer(&self.samples, 0, bytemuck::cast_slice(&instances));
        }
        let fe = 254.0 / 255.0;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("trails led"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.led,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if d.clear { wgpu::LoadOp::Clear(wgpu::Color { r: fe, g: fe, b: fe, a: 0.0 }) } else { wgpu::LoadOp::Load },
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if 0 < n {
            pass.set_pipeline(&self.copy);
            pass.set_bind_group(0, &t.group, &[]);
            pass.set_vertex_buffer(0, self.samples.slice(..));
            pass.draw(0..4, 0..n as u32);
        }
    }

    /// The strips, in the resumed scene pass.
    pub fn strips(&self, queue: &wgpu::Queue, pass: &mut wgpu::RenderPass<'_>, d: &TrailDraw, offset: [f32; 2]) {
        let n = d.strips.len().min(TRAILS);
        if n == 0 {
            return;
        }
        let mut strips = d.strips[..n].to_vec();
        // DLSS's jitter (zero without it).
        for v in strips.iter_mut().flatten() {
            v.ndc[0] += offset[0];
            v.ndc[1] += offset[1];
        }
        queue.write_buffer(&self.vertices, 0, bytemuck::cast_slice(&strips));
        pass.set_pipeline(&self.strip);
        pass.set_bind_group(0, &self.strip_group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        for k in 0..n as u32 {
            let first = k * 2 * POINTS as u32;
            pass.draw(first..first + 2 * POINTS as u32, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zbuf::{gs_z, stored};

    #[test]
    fn the_mark_passes_as_gequal_on_the_16_bit_z() {
        // Near 0.5, far 600: the mark against scene pixels around it, ties included (same Z step: drawn).
        let depth = |d: f64| 600.0 * (d - 0.5) / (d * 599.5);
        let mut ties = 0;
        for i in 0..400 {
            let m = 20.0 + i as f64 * 0.37;
            for k in -20..=20 {
                let p = m + k as f64 * 0.0002 * m;
                let (zm, zp) = (gs_z(depth(m)), gs_z(depth(p)));
                let (xm, xp) = (65535.0 * depth(m), 65535.0 * depth(p));
                if (xm - xm.round()).abs() < 0.05 || (xp - xp.round()).abs() < 0.05 {
                    continue;
                }
                assert_eq!(marked(depth(m) as f32, stored(depth(p) as f32)), zp <= zm, "{m} {p}");
                ties += (zm == zp && m != p) as u32;
            }
        }
        assert!(ties > 0);
        // Over the clear (stored 65535, Z 0) the mark is always drawn.
        assert!(marked(depth(590.0) as f32, 65535));
    }
}

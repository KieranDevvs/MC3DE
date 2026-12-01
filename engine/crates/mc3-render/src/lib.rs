//! MC3DE renderer on wgpu (Vulkan, DX12, Metal, OpenGL). Draws [`mc3_assets::Scene`]s with the city material
//! model (simple / window / detail layers) in one pass per primitive, instanced per placed mesh.
//!
//! A renderer holds several models (`add_model`): static ones (a city) and dynamic ones (a car) whose instance
//! transforms are replaced each frame with `set_instances`.

use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use mc3_assets::{Layer, Scene};
use wgpu::util::DeviceExt;

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuVertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 4],
    uv0: [f32; 2],
    uv1: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialParams {
    base_color: [f32; 4],
    tint: [f32; 4],
    scale: [f32; 2],
    kind: u32,
    flags: u32,
}

struct GpuPrimitive {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    material: usize,
}

/// Draw call: one primitive for a run of instances (instances of a mesh are contiguous in the instance buffer).
struct Batch {
    primitive: usize,
    instances: std::ops::Range<u32>,
}

struct GpuModel {
    material_groups: Vec<wgpu::BindGroup>,
    primitives: Vec<GpuPrimitive>,
    instance_buffer: wgpu::Buffer,
    /// Buffer slot -> scene instance index (instances are sorted by mesh for batching).
    order: Vec<usize>,
    batches: Vec<Batch>,
    visible: bool,
}

/// Handle to a model added to the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelId(usize);

pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    material_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    white: wgpu::TextureView,
    models: Vec<GpuModel>,
    pub color_format: wgpu::TextureFormat,
}

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, color_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
        });
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX)],
        });
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                texture_entry(1),
                texture_entry(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene"),
            bind_group_layouts: &[Some(&camera_layout), Some(&material_layout)],
            immediate_size: 0,
        });

        const VERTEX_ATTRS: [wgpu::VertexAttribute; 5] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x2, 4 => Float32x2];
        const INSTANCE_ATTRS: [wgpu::VertexAttribute; 4] =
            wgpu::vertex_attr_array![5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4];
        // Alpha handling is per material in the shader (alpha test); blended materials are a later item (R-08).
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &VERTEX_ATTRS,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &INSTANCE_ATTRS,
                    }),
                ],
            },
            // Mirrored instances (negative determinant) flip winding; the PS2 data is drawn without culling.
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() }],
        });
        let white = texture(device, queue, 1, 1, &[255, 255, 255, 255]);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { pipeline, camera_buffer, camera_group, material_layout, sampler, white, models: Vec::new(), color_format }
    }

    /// Uploads a scene. Its instance transforms start as the scene's and can be replaced with [`Self::set_instances`].
    pub fn add_model(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) -> ModelId {
        let views: Vec<wgpu::TextureView> =
            scene.textures.iter().map(|t| texture(device, queue, t.width, t.height, &t.rgba)).collect();

        let material_groups = scene
            .materials
            .iter()
            .map(|m| {
                let (kind, layer, tint, scale) = match m.layer {
                    Layer::None => (0, None, [1.0; 4], [1.0; 2]),
                    Layer::Window { texture, tint } => (1, Some(texture), tint, [1.0; 2]),
                    Layer::Detail { texture, scale } => (2, Some(texture), [1.0; 4], scale),
                };
                // Approximation until per-material GS blend/test state is mapped (checklist X-06/X-07, R-08): alpha
                // is coverage (alpha test) only for mostly-binary-alpha textures with real holes (foliage, fences);
                // otherwise it is ignored (road markings keep their colour where alpha is 0).
                let cutout = m.base.and_then(|i| scene.textures.get(i)).is_some_and(|t| {
                    let n = t.rgba.len() / 4;
                    let zero = t.rgba.chunks_exact(4).filter(|p| p[3] < 8).count();
                    let full = t.rgba.chunks_exact(4).filter(|p| p[3] > 247).count();
                    (zero + full) * 5 >= n * 4 && zero * 20 >= n
                });
                let flags = m.base.is_some() as u32 | (!cutout as u32) << 1;
                let params = MaterialParams { base_color: m.base_color, tint, scale, kind, flags };
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: bytemuck::bytes_of(&params),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let base_view = m.base.and_then(|i| views.get(i)).unwrap_or(&self.white);
                let layer_view = layer.and_then(|i| views.get(i)).unwrap_or(&self.white);
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.material_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(base_view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(layer_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    ],
                })
            })
            .collect();

        let mut primitives = Vec::new();
        let mut mesh_primitives = Vec::new();
        for mesh in &scene.meshes {
            let start = primitives.len();
            for p in &mesh.primitives {
                let vertices: Vec<GpuVertex> = p
                    .vertices
                    .iter()
                    .map(|v| GpuVertex { position: v.position, normal: v.normal, color: v.color, uv0: v.uv0, uv1: v.uv1 })
                    .collect();
                primitives.push(GpuPrimitive {
                    vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: bytemuck::cast_slice(&vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
                    indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: bytemuck::cast_slice(&p.indices),
                        usage: wgpu::BufferUsages::INDEX,
                    }),
                    index_count: p.indices.len() as u32,
                    material: p.material,
                });
            }
            mesh_primitives.push(start..primitives.len());
        }
        let mut order: Vec<usize> = (0..scene.instances.len()).collect();
        order.sort_by_key(|&i| scene.instances[i].mesh);
        let mut batches = Vec::new();
        let mut i = 0;
        while i < order.len() {
            let mesh = scene.instances[order[i]].mesh;
            let mut j = i;
            while j < order.len() && scene.instances[order[j]].mesh == mesh {
                j += 1;
            }
            for primitive in mesh_primitives[mesh].clone() {
                batches.push(Batch { primitive, instances: i as u32..j as u32 });
            }
            i = j;
        }
        let matrices: Vec<[f32; 16]> = order.iter().map(|&i| scene.instances[i].transform.to_cols_array()).collect();
        let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("instances"),
            contents: if matrices.is_empty() { &[0u8; 64] } else { bytemuck::cast_slice(&matrices) },
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        self.models.push(GpuModel { material_groups, primitives, instance_buffer, order, batches, visible: true });
        ModelId(self.models.len() - 1)
    }

    /// Replaces a model's instance transforms (indexed like the scene's `instances`).
    pub fn set_instances(&self, queue: &wgpu::Queue, model: ModelId, transforms: &[Mat4]) {
        let m = &self.models[model.0];
        let data: Vec<[f32; 16]> = m.order.iter().map(|&i| transforms[i].to_cols_array()).collect();
        if !data.is_empty() {
            queue.write_buffer(&m.instance_buffer, 0, bytemuck::cast_slice(&data));
        }
    }

    pub fn set_visible(&mut self, model: ModelId, visible: bool) {
        self.models[model.0].visible = visible;
    }

    /// Renders all visible models into `color` (format = `color_format`) with the given depth view.
    pub fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, color: &wgpu::TextureView, depth: &wgpu::TextureView, view_proj: Mat4) {
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::cast_slice(&view_proj.to_cols_array()));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.02, g: 0.03, b: 0.06, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.camera_group, &[]);
            for model in self.models.iter().filter(|m| m.visible) {
                pass.set_vertex_buffer(1, model.instance_buffer.slice(..));
                for batch in &model.batches {
                    let p = &model.primitives[batch.primitive];
                    pass.set_bind_group(1, &model.material_groups[p.material], &[]);
                    pass.set_vertex_buffer(0, p.vertices.slice(..));
                    pass.set_index_buffer(p.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..p.index_count, 0, batch.instances.clone());
                }
            }
        }
        queue.submit([encoder.finish()]);
    }

    pub fn draw_calls(&self) -> usize {
        self.models.iter().filter(|m| m.visible).map(|m| m.batches.len()).sum()
    }
}

fn texture(device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, rgba: &[u8]) -> wgpu::TextureView {
    // Rgba8Unorm: no sRGB conversion (the PS2 output is not gamma-managed either).
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            rgba,
        )
        .create_view(&Default::default())
}

pub fn create_depth(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// Renders one frame offscreen and returns tightly packed RGBA8 pixels (for screenshots and tests).
pub fn render_offscreen(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &Renderer, width: u32, height: u32, view_proj: Mat4) -> Result<Vec<u8>> {
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: renderer.color_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth = create_depth(device, width, height);
    renderer.render(device, queue, &target.create_view(&Default::default()), &depth, view_proj);

    let row = (width * 4).div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).context("device poll")?;
    rx.recv()?.context("map readback")?;
    let data = slice.get_mapped_range().map_err(|e| anyhow::anyhow!("map range: {e:?}"))?;
    let bgra = matches!(renderer.color_format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height as usize {
        let line = &data[y * row as usize..][..width as usize * 4];
        for px in line.chunks_exact(4) {
            out.extend_from_slice(&if bgra { [px[2], px[1], px[0], 255] } else { [px[0], px[1], px[2], 255] });
        }
    }
    Ok(out)
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

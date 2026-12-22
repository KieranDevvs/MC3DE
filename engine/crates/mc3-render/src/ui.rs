//! 2D layer (R-24): sprites in pixel coordinates drawn over the finished frame (text, HUD, menus).

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

/// How a texture is sampled: wrap per axis (repeat, else clamp to edge) and the filter (bilinear, else nearest).
/// `add_texture` clamps with nearest filtering; the game's textures name theirs (tex.md "Sampling state"), and Flash
/// textures take their GS CLAMP_1 / TEX1_1 (`mc3_assets::flash::FlashPack::sampling`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiSampling {
    pub repeat_u: bool,
    pub repeat_v: bool,
    pub bilinear: bool,
    /// Sampled as the GS samples it (bilinear textures): at a pixel's whole coordinate, half a GS pixel before the
    /// centre, with the filter's weights cut to 1/16 (tex.md "Sampling state").
    pub gs: bool,
}

impl UiSampling {
    /// A `.tex` with `flags2` 0: FUN_0052B8A0 loads it bilinear and repeating.
    pub const TEX: UiSampling = UiSampling { repeat_u: true, repeat_v: true, bilinear: true, gs: true };
    /// The same with flag 0x40000 cleared: the damage meter, speedometer and tachometer.
    pub const TEX_NEAREST: UiSampling = UiSampling { bilinear: false, gs: false, ..UiSampling::TEX };
    /// A texture cut out of a `.tex`, whose edges have no neighbours to repeat.
    pub const CUT: UiSampling = UiSampling { repeat_u: false, repeat_v: false, bilinear: true, gs: true };
}

/// A texture registered with the 2D layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UiTexture(usize);

/// One quad: destination rectangle in pixels (x, y, w, h; origin top-left), source rectangle in texture UVs
/// (u0, v0, u1, v1) and an RGBA tint (multiplied with the texture).
#[derive(Clone, Copy, Debug)]
pub struct Sprite {
    pub texture: UiTexture,
    pub dst: [f32; 4],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    /// Explicit corner positions (top-left, top-right, bottom-left, bottom-right; for rotated quads such as gauge
    /// needles). When set, `dst` is ignored.
    pub corners: Option<[[f32; 2]; 4]>,
    /// Optional mask (see ui.wgsl).
    pub mask: Option<Mask>,
}

/// A mask for a sprite: a texture whose alpha limits the sprite, with UVs per corner (same order as `corners`).
#[derive(Clone, Copy, Debug)]
pub struct Mask {
    pub texture: UiTexture,
    pub uv: [[f32; 2]; 4],
    /// GS ALPHA_1 mode 9 behaviour: the result's alpha is the mask's alone (source alpha ignored).
    pub dest_alpha: bool,
    /// GS ALPHA_1 0x58 (FUN_0052ECB8 preset 0xB): Cs · Ad + Cd, additive weighted by the mask's alpha.
    pub additive: bool,
    /// The sprite's own UVs per corner in place of its `uv` rectangle (a quad cut by the clipper).
    pub corner_uv: Option<[[f32; 2]; 4]>,
}

impl Sprite {
    /// An axis-aligned, unmasked sprite.
    pub fn new(texture: UiTexture, dst: [f32; 4], uv: [f32; 4], color: [f32; 4]) -> Sprite {
        Sprite { texture, dst, uv, color, corners: None, mask: None }
    }
}

/// A vertex of a free triangle list (`UiLayer::draw_triangles`): pixel position, texture UV and RGBA colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// A GS line (PRIM 1 / 2, AA1 off) from `a` to `b` as two triangles, all in GS pixels: the GS lights one pixel per step
/// along the longer axis, the nearest to the line across it (PCSX2's GSRasterizer::DrawEdgeLine), so it is a band one
/// pixel thick across that axis, half a pixel on from the GS's whole coordinates. The end pixels' diamond rule is not
/// kept.
pub fn gs_line(a: [f32; 2], b: [f32; 2]) -> [[f32; 2]; 6] {
    let (dx, dy) = ((b[0] - a[0]).abs(), (b[1] - a[1]).abs());
    let t = if dy <= dx { [0.0, 0.5] } else { [0.5, 0.0] };
    let p = |q: [f32; 2], s: f32| [q[0] + 0.5 + s * t[0], q[1] + 0.5 + s * t[1]];
    let (a0, a1, b0, b1) = (p(a, -1.0), p(a, 1.0), p(b, -1.0), p(b, 1.0));
    [a0, b0, a1, b0, b1, a1]
}

/// Triangles sharing one texture (three vertices each), drawn with normal alpha blending.
#[derive(Clone, Debug)]
pub struct UiTriangles {
    pub texture: UiTexture,
    pub vertices: Vec<UiVertex>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
    mask_uv: [f32; 2],
    mode: f32,
    /// 1 for a texture sampled as the GS does (`UiSampling::gs`); the mask's likewise.
    gs: [f32; 2],
}

pub struct UiLayer {
    pipeline: wgpu::RenderPipeline,
    /// The same with blend src · alpha + dst (masks with `additive`).
    additive: wgpu::RenderPipeline,
    screen_buffer: wgpu::Buffer,
    screen_group: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Samplers other than the default one, made on first use.
    samplers: Vec<(UiSampling, wgpu::Sampler)>,
    textures: Vec<(wgpu::BindGroup, u32, u32)>,
    /// The textures with `UiSampling::gs`, by texture index.
    gs: Vec<bool>,
    /// The 2D frame fills the target instead of keeping 4:3 (the `hud_aspect` setting).
    pub stretch: bool,
    /// Textures that can be rewritten each frame (movie frames), by texture index.
    dynamic: Vec<(usize, wgpu::Texture)>,
    /// 1x1 opaque white: the mask of unmasked sprites.
    white: UiTexture,
    /// Textures several owners ask for, by name.
    shared: Vec<(&'static str, UiTexture)>,
}

impl UiLayer {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> UiLayer {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ui.wgsl").into()),
        });
        let screen_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui screen"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui"),
            bind_group_layouts: &[Some(&screen_layout), Some(&texture_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        const ATTRS: [wgpu::VertexAttribute; 6] =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x2, 4 => Float32, 5 => Float32x2];
        let make = |blend: wgpu::BlendState| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_ui"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &ATTRS,
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_ui"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let pipeline = make(wgpu::BlendState::ALPHA_BLENDING);
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let additive = make(wgpu::BlendState { color: add, alpha: add });
        let screen_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui screen"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let screen_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui screen"),
            layout: &screen_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: screen_buffer.as_entire_binding() }],
        });
        // Glyphs are drawn at their pixel size: nearest filtering keeps them crisp.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { ..Default::default() });
        UiLayer { pipeline, additive, screen_buffer, screen_group, texture_layout, sampler, samplers: Vec::new(), textures: Vec::new(), gs: Vec::new(), stretch: false,
            dynamic: Vec::new(), white: UiTexture(0), shared: Vec::new() }
    }

    /// Creates the layer and its built-in white texture (call once, before adding textures).
    pub fn with_white(device: &wgpu::Device, queue: &wgpu::Queue, color_format: wgpu::TextureFormat) -> UiLayer {
        let mut ui = UiLayer::new(device, color_format);
        ui.white = ui.add_texture(device, queue, 1, 1, &[255, 255, 255, 255]);
        ui
    }

    /// The built-in white texture (for untextured fills).
    pub fn white(&self) -> UiTexture {
        self.white
    }

    /// Uploads an RGBA8 texture for sprites.
    pub fn add_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, rgba: &[u8]) -> UiTexture {
        self.add_texture_sampled(device, queue, width, height, rgba, UiSampling::default())
    }

    /// The texture `name`, uploaded on the first call: RGBA8 of `width` x `height`, sampled trilinearly with two
    /// smaller levels (for pictures drawn below their size). Neighbouring pictures need four clear pixels between them.
    pub fn shared_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, name: &'static str, (width, height, rgba): (u32, u32, &[u8])) -> UiTexture {
        if let Some((_, t)) = self.shared.iter().find(|(n, _)| *n == name) {
            return *t;
        }
        let mut data = rgba.to_vec();
        let (mut level, mut w, mut h) = (rgba.to_vec(), width as usize, height as usize);
        let mut levels = 1;
        while levels < 3 && w % 2 == 0 && h % 2 == 0 {
            let mut next = Vec::with_capacity(level.len() / 4);
            for y in 0..h / 2 {
                for x in 0..w / 2 {
                    for c in 0..4 {
                        let at = |dx: usize, dy: usize| u32::from(level[((2 * y + dy) * w + 2 * x + dx) * 4 + c]);
                        next.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                    }
                }
            }
            data.extend_from_slice(&next);
            (level, w, h, levels) = (next, w / 2, h / 2, levels + 1);
        }
        let view = device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some(name),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: levels,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &data,
            )
            .create_view(&Default::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(name),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(name),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        self.textures.push((group, width, height));
        self.gs.push(false);
        let t = UiTexture(self.textures.len() - 1);
        self.shared.push((name, t));
        t
    }

    fn make_sampler(&mut self, device: &wgpu::Device, sampling: UiSampling) {
        if sampling != UiSampling::default() && !self.samplers.iter().any(|(s, _)| *s == sampling) {
            let wrap = |r: bool| if r { wgpu::AddressMode::Repeat } else { wgpu::AddressMode::ClampToEdge };
            let filter = if sampling.bilinear { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest };
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("ui sampler"),
                address_mode_u: wrap(sampling.repeat_u),
                address_mode_v: wrap(sampling.repeat_v),
                mag_filter: filter,
                min_filter: filter,
                ..Default::default()
            });
            self.samplers.push((sampling, sampler));
        }
    }

    /// Uploads an RGBA8 texture sampled as `sampling` says.
    pub fn add_texture_sampled(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, rgba: &[u8], sampling: UiSampling) -> UiTexture {
        self.make_sampler(device, sampling);
        let sampler = self.samplers.iter().find(|(s, _)| *s == sampling).map_or(&self.sampler, |(_, s)| s);
        let view = device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("ui texture"),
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
            .create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui texture"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        });
        self.textures.push((group, width, height));
        self.gs.push(sampling.gs);
        UiTexture(self.textures.len() - 1)
    }

    /// A texture whose pixels can be replaced with `update_texture` (movie frames, R-25).
    pub fn add_dynamic_texture(&mut self, device: &wgpu::Device, width: u32, height: u32) -> UiTexture {
        self.add_dynamic_texture_sampled(device, width, height, UiSampling::default())
    }

    /// `add_dynamic_texture` sampled as `sampling` says.
    pub fn add_dynamic_texture_sampled(&mut self, device: &wgpu::Device, width: u32, height: u32, sampling: UiSampling) -> UiTexture {
        self.make_sampler(device, sampling);
        let sampler = self.samplers.iter().find(|(s, _)| *s == sampling).map_or(&self.sampler, |(_, s)| s);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ui dynamic texture"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui dynamic texture"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        });
        self.textures.push((group, width, height));
        self.gs.push(sampling.gs);
        self.dynamic.push((self.textures.len() - 1, texture));
        UiTexture(self.textures.len() - 1)
    }

    /// Replaces a dynamic texture's RGBA8 pixels (ignored for textures not made by `add_dynamic_texture`).
    pub fn update_texture(&self, queue: &wgpu::Queue, t: UiTexture, rgba: &[u8]) {
        let Some((_, texture)) = self.dynamic.iter().find(|(i, _)| *i == t.0) else { return };
        let (_, w, h) = self.textures[t.0];
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }

    /// Size of a registered texture in pixels.
    pub fn texture_size(&self, t: UiTexture) -> (u32, u32) {
        let (_, w, h) = self.textures[t.0];
        (w, h)
    }

    /// The screen uniform: the target's size, and half a GS pixel in target pixels. The 2D frame is 512 x 448 GS
    /// pixels over the target, or over its 4:3 part without `stretch`; a 512 x 448 target is that frame itself.
    fn screen(&self, width: u32, height: u32) -> [f32; 4] {
        let (w, h) = (width as f32, height as f32);
        let (fw, fh) = if self.stretch || (width, height) == (512, 448) { (w, h) } else { (w.min(h * 4.0 / 3.0), h.min(w * 3.0 / 4.0)) };
        [w, h, 0.5 * fw / 512.0, 0.5 * fh / 448.0]
    }

    /// Draws triangle batches (colours and UVs per vertex, e.g. the front end's Flash shapes and text, the world
    /// labels' lines) over the output, in order, with the
    /// sprites' blending and no mask.
    pub fn draw_triangles(&self, device: &wgpu::Device, queue: &wgpu::Queue, output: &wgpu::TextureView, width: u32, height: u32, batches: &[UiTriangles]) {
        let count: usize = batches.iter().map(|b| b.vertices.len()).sum();
        if count == 0 {
            return;
        }
        queue.write_buffer(&self.screen_buffer, 0, bytemuck::cast_slice(&self.screen(width, height)));
        let mut vertices = Vec::with_capacity(count);
        for b in batches {
            let gs = [self.gs[b.texture.0] as u32 as f32, 0.0];
            vertices.extend(b.vertices.iter().map(|v| Vertex { pos: v.pos, uv: v.uv, color: v.color, mask_uv: [0.5, 0.5], mode: 0.0, gs }));
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui triangles"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ui triangles") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui triangles"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.screen_group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.set_bind_group(2, &self.textures[self.white.0].0, &[]);
            let mut start = 0u32;
            for b in batches {
                let n = b.vertices.len() as u32;
                if n > 0 {
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(1, &self.textures[b.texture.0].0, &[]);
                    pass.draw(start..start + n, 0..1);
                }
                start += n;
            }
        }
        queue.submit([encoder.finish()]);
    }

    /// Draws `sprites` (in order) over `output`, which is `width` x `height` pixels.
    pub fn draw(&self, device: &wgpu::Device, queue: &wgpu::Queue, output: &wgpu::TextureView, width: u32, height: u32, sprites: &[Sprite]) {
        if sprites.is_empty() {
            return;
        }
        queue.write_buffer(&self.screen_buffer, 0, bytemuck::cast_slice(&self.screen(width, height)));
        let mut vertices = Vec::with_capacity(sprites.len() * 6);
        for s in sprites {
            let [x, y, w, h] = s.dst;
            let [tl, tr, bl, br] = s.corners.unwrap_or([[x, y], [x + w, y], [x, y + h], [x + w, y + h]]);
            let [u0, v0, u1, v1] = s.uv;
            let (muv, mode) = match &s.mask {
                Some(m) => (m.uv, if m.additive { 2.0 } else if m.dest_alpha { 1.0 } else { 0.0 }),
                None => ([[0.5, 0.5]; 4], 0.0),
            };
            let gs = [self.gs[s.texture.0] as u32 as f32, s.mask.is_some_and(|m| self.gs[m.texture.0]) as u32 as f32];
            let v = |p: [f32; 2], u: f32, vv: f32, mi: usize| Vertex { pos: p, uv: [u, vv], color: s.color, mask_uv: muv[mi], mode, gs };
            let q = s.mask.and_then(|m| m.corner_uv).unwrap_or([[u0, v0], [u1, v0], [u0, v1], [u1, v1]]);
            let c = [tl, tr, bl, br];
            vertices.extend([0, 1, 2, 1, 3, 2].map(|i| v(c[i], q[i][0], q[i][1], i)));
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ui") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.screen_group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            // Consecutive sprites with the same texture, mask and blend share one draw.
            let key = |s: &Sprite| (s.texture, s.mask.map_or(self.white, |m| m.texture), s.mask.is_some_and(|m| m.additive));
            let mut start = 0;
            while start < sprites.len() {
                let (t, m, add) = key(&sprites[start]);
                let mut end = start + 1;
                while end < sprites.len() && key(&sprites[end]) == (t, m, add) {
                    end += 1;
                }
                pass.set_pipeline(if add { &self.additive } else { &self.pipeline });
                pass.set_bind_group(1, &self.textures[t.0].0, &[]);
                pass.set_bind_group(2, &self.textures[m.0].0, &[]);
                pass.draw((start * 6) as u32..(end * 6) as u32, 0..1);
                start = end;
            }
        }
        queue.submit([encoder.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixels of a one-pixel-per-unit target whose centres the band's two triangles cover.
    fn covered(a: [f32; 2], b: [f32; 2]) -> Vec<(i32, i32)> {
        let t = gs_line(a, b);
        let inside = |t: &[[f32; 2]], p: [f32; 2]| {
            let e = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
            let s = [e(t[0], t[1]), e(t[1], t[2]), e(t[2], t[0])];
            s.iter().all(|v| 0.0 < *v) || s.iter().all(|v| *v < 0.0)
        };
        (0..12).flat_map(|y| (0..12).map(move |x| (x, y))).filter(|&(x, y)| t.chunks(3).any(|t| inside(t, [x as f32 + 0.5, y as f32 + 0.5]))).collect()
    }

    #[test]
    fn a_gs_line_lights_the_nearest_pixel_per_step() {
        // x from 0.9 to 8.9 (steps 1..=8), y = 2 + 0.27 x: the nearest whole y at each step.
        let y = |x: f32| 2.0 + 0.27 * x;
        let mut want: Vec<_> = (1..=8).map(|x| (x, (y(x as f32) + 0.5).floor() as i32)).collect();
        want.sort_by_key(|p| (p.1, p.0));
        assert_eq!(covered([0.9, y(0.9)], [8.9, y(8.9)]), want);
        // The same line with its axes swapped.
        let mut want: Vec<_> = want.into_iter().map(|(x, y)| (y, x)).collect();
        want.sort_by_key(|p| (p.1, p.0));
        assert_eq!(covered([y(0.9), 0.9], [y(8.9), 8.9]), want);
    }
}

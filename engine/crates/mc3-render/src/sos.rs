//! The sense-of-speed effect (glow.md "Sense of speed", R-16): the `mcSenseOfSpeed` renderer (slot 14, pass mask
//! 0x80, so in the scene loop's pass 0x80 right after the colour filter (slot 12) and before the cars' pass 0x100)
//! calls FUN_001DC108, which sets the glow object's blur fields and calls FUN_001CA438(w, f, fade, glow):
//!
//! - **Source** (the glow object's 256 × 256 +0x24):
//!   - +0xD4 set (plain speed): FUN_001DF1A0 fills a CLUT from `g_motionBlurFadeStart` / `End` (shift +0x54 = 0)
//!     and FUN_001E08E8 remaps the 16-bit depth buffer through it (Z read as PSMT8H, its high byte the index, in two
//!     halves of block sprites) into +0x30, so +0x30 = CLUT[Z >> 8] in every channel; the frame (+0x2C, the draw
//!     buffer) is copied into +0x34's RGB, +0x30 into +0x34's alpha, and +0x34 (512 × 448) into +0x24, each copy a
//!     FUN_0052AFB0 sprite with RGBAQ 0x80FFFFFF halved (texel × 0x7F >> 7, alpha kept) and bilinear;
//!   - +0xD4 clear: the frame copied into +0x24 the same way, then FUN_001C9928's fan writes its alpha only:
//!     centre (fade · 255 + 1) >> 1, the five rim vertices 0x80, Gouraud (the immediate-mode default IIP 1,
//!     FUN_0052F678 → FUN_0052EDE0(1)), so alpha = fade + (0x80 − fade) · max(|x|, |y|) over the target.
//!   - +0xD4 set, last: FUN_001C9C78 (+0xC9) draws the listed traffic cars and trains into +0x24 with the scene's
//!     camera, alpha only (DAT_70000084 = 8), without a depth test or a blend: [`Mover`].
//! - **Layers**: for i = 1..+0x340, d = i · +0x344 · f; for each screen corner c, u = normalise(centre − c), the
//!   outer set c + u · d and the inner set c − u · d, each drawn as a GS sprite from its corner 0 to corner 3 (+0xC7
//!   set), UV 0.5..255.5 of +0x24, RGBAQ (lerp(+0x32C, +0x320, 1 − w) · 255, ((α_i · 255) + 1) >> 1) with α_i =
//!   +0x348 · w · (1 − {0.2, 0.4, 0.6, 0.8, 1.0}[i − 1]) (table 0x63C978), drawn when α_i > 0.01, normal blend
//!   (ALPHA 0x44: (Cs − Cd) · As >> 7 + Cd, As = texel alpha × vertex alpha >> 7), RGB only (FBMSK alpha).
//!
//! GS units throughout: colour bytes 0..255, alpha 0x80 = 1.

use bytemuck::{Pod, Zeroable};

/// The work texture +0x24's size.
pub const SOURCE_SIZE: u32 = 256;
/// The PS2 frame (DAT_0070E510 × DAT_0070E514).
pub const PS2_FRAME: (f32, f32) = (512.0, 448.0);
/// DAT_0070E5C0 for a 16-bit depth buffer (FUN_00527C38 with 16 bits: 0x477FFF00), the viewport's Z range.
pub const Z_RANGE: f32 = 65535.0;
/// Most layers the alpha table holds (0x63C978: five floats).
pub const MAX_LAYERS: usize = 5;
/// The layers' alpha table at 0x63C978 (with +0xC7 set).
pub const LAYER_ALPHA: [f32; MAX_LAYERS] = [0.2, 0.4, 0.6, 0.8, 1.0];

/// What FUN_001CA438 draws this frame, from FUN_001DC108 and the glow object's fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SosDraw {
    /// Glow +0xD4: the plain-speed path (the source alpha from the depth buffer), else the fan's.
    pub plain: bool,
    /// The first argument, w (the blend weight).
    pub weight: f32,
    /// The second argument, f (scales the layer step).
    pub scale: f32,
    /// The third argument, the fan's centre alpha (0 in a race, 0.1 in the front end).
    pub fade: f32,
    /// +0x340: the layer count.
    pub layers: i32,
    /// +0x344: the layer step.
    pub step: f32,
    /// +0x348: the alpha.
    pub alpha: f32,
    /// +0x338 / +0x33C: the blur centre (screen −1..1, y down).
    pub centre: [f32; 2],
    /// +0x320: the colour at w = 0.
    pub color_a: [f32; 3],
    /// +0x32C: the colour at w = 1.
    pub color_b: [f32; 3],
    /// `g_motionBlurFadeStart` / `g_motionBlurFadeEnd` (0x614840 / 0x614844).
    pub fade_start: f32,
    pub fade_end: f32,
}

/// A traffic car or train in FUN_001C9C78's lists: its weight replaces the source's alpha where it draws (also where
/// the scene hides it: ZTST ALWAYS), so one moving with the player is blurred less than its depth alone says.
#[derive(Clone, Debug, PartialEq)]
pub struct Mover {
    pub model: super::ModelId,
    /// Per node of one copy of the model (the scene's first instances); a zero matrix is not drawn.
    pub transforms: Vec<glam::Mat4>,
    /// The base colour's alpha byte ((f · 255) + 1) >> 1.
    pub alpha: u8,
}

/// The vertex data of a mover's node: the matrix and the alpha byte.
pub(crate) const MOVER_STRIDE: u64 = 68;

/// The movers' draws: (model, primitive, instance) over one instance buffer.
pub(crate) struct MoverDraws {
    pub instances: wgpu::Buffer,
    pub draws: Vec<(usize, usize, u32)>,
}

/// One layer sprite: its rectangle in 1/16 PS2 pixels (x0, y0, x1, y1) and RGBAQ bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    pub rect: [i32; 4],
    pub rgba: [u8; 4],
}

/// GS byte of a float colour: (int)(c · 255) & 0xFF (cvt.w.s truncates).
fn byte(c: f32) -> u8 {
    ((c * 255.0) as i32 & 0xFF) as u8
}

/// A float alpha as the game packs it: ((int)(a · 255) & 0xFF) + 1 >> 1.
pub fn alpha_byte(a: f32) -> u8 {
    ((((a * 255.0) as i32 & 0xFF) + 1) >> 1) as u8
}

/// FUN_001DF1A0 with shift 0 (glow +0x54): entry j = clamp((j / 255 − start) / (end − start), 0, 1) · 255,
/// truncated (above `end` exactly 1, below `start` 0).
pub fn clut(start: f32, end: f32) -> [u8; 256] {
    std::array::from_fn(|j| {
        let v = j as f32 / 255.0;
        let t = if end < v {
            1.0
        } else if v < start {
            0.0
        } else {
            (v - start) / (end - start)
        };
        (t.clamp(0.0, 1.0) * 255.0) as i32 as u8
    })
}

/// The GS depth of a pixel from the engine's [0, 1] depth (perspective_rh with the game's near / far): the viewport
/// maps NDC z with +0x78 = −32767.5 and +0x88 = 32767.5 (FUN_00530F30 with Z range 65535 and offset DAT_00715C90 =
/// 0), so Z = 65535 · n (f − d) / (d (f − n)) = 65535 · (1 − depth), clamped to the 16-bit buffer.
pub fn gs_depth(depth: f32) -> u32 {
    (Z_RANGE * (1.0 - depth)).clamp(0.0, Z_RANGE) as u32
}

/// The plain path's source alpha at a pixel: CLUT[Z >> 8].
pub fn depth_weight(clut: &[u8; 256], depth: f32) -> u8 {
    clut[(gs_depth(depth) >> 8) as usize]
}

/// FUN_001C9928's alpha at the 256 × 256 target's pixel (p, q): centre byte `fade` to 0x80 at the square's rim.
pub fn fan_alpha(fade: u8, p: f32, q: f32) -> u8 {
    let x = (p / 128.0 - 1.0).abs();
    let y = (q / 128.0 - 1.0).abs();
    let m = x.max(y).min(1.0);
    (fade as f32 + (128.0 - fade as f32) * m) as u8
}

impl SosDraw {
    /// FUN_001CA438's gate: +0x348 · w ≥ 0.001 (and glow +0xC8, always set).
    pub fn draws(&self) -> bool {
        0.001 <= self.alpha * self.weight
    }

    /// The layer sprites in draw order (per layer the outer set, then the inner set), mapped to the PS2 frame:
    /// x = (X + 1) / 2 · 512 · 16, y = (Y + 1) / 2 · 448 · 16 (the frame offset added before FUN_00550BE0's
    /// truncation is positive, so the truncation floors).
    pub fn sprites(&self) -> Vec<Sprite> {
        let w = self.weight;
        let rgb = [0, 1, 2].map(|k| byte(self.color_b[k] + (self.color_a[k] - self.color_b[k]) * (1.0 - w)));
        let corners = [[-1.0f32, -1.0], [-1.0, 1.0], [1.0, -1.0], [1.0, 1.0]];
        let mut out = Vec::new();
        for i in 1..=self.layers.clamp(0, MAX_LAYERS as i32) {
            let d = i as f32 * self.step * self.scale;
            let mut outer = [[0.0f32; 2]; 4];
            let mut inner = [[0.0f32; 2]; 4];
            for (k, c) in corners.iter().enumerate() {
                let (dx, dy) = (self.centre[0] - c[0], self.centre[1] - c[1]);
                let l2 = dx * dx + dy * dy;
                let r = if 0.0 < l2 { 1.0 / l2.sqrt() } else { 0.0 };
                let u = [dx * r, dy * r];
                outer[k] = [c[0] + u[0] * d, c[1] + u[1] * d];
                inner[k] = [c[0] - u[0] * d, c[1] - u[1] * d];
            }
            let a = self.alpha * w * (1.0 - LAYER_ALPHA[(i - 1) as usize]);
            if a <= 0.01 {
                continue;
            }
            let rgba = [rgb[0], rgb[1], rgb[2], alpha_byte(a)];
            let gs = |p: [f32; 2]| [((p[0] + 1.0) * 0.5 * PS2_FRAME.0 * 16.0).floor() as i32, ((p[1] + 1.0) * 0.5 * PS2_FRAME.1 * 16.0).floor() as i32];
            for set in [outer, inner] {
                let (a0, a3) = (gs(set[0]), gs(set[3]));
                out.push(Sprite { rect: [a0[0], a0[1], a3[0], a3[1]], rgba });
            }
        }
        out
    }
}

/// The source pass's and the layers' uniform.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct SosUniform {
    /// The scene target's size, x / y; z: 1 for the plain path; w: the fan's centre alpha byte.
    pub scene: [f32; 4],
    /// The layer count.
    pub count: [u32; 4],
    /// The CLUT, four entries per vector.
    pub clut: [[f32; 4]; 64],
    /// Per sprite: the rectangle in 1/16 PS2 pixels.
    pub rects: [[f32; 4]; 2 * MAX_LAYERS],
    /// Per sprite: the RGBAQ bytes.
    pub colors: [[f32; 4]; 2 * MAX_LAYERS],
    /// The scene's view-projection, for the movers.
    pub view_proj: [[f32; 4]; 4],
}

impl SosUniform {
    pub fn new(s: &SosDraw, scene: (u32, u32)) -> SosUniform {
        let table = clut(s.fade_start, s.fade_end);
        let sprites = s.sprites();
        let mut u = SosUniform {
            scene: [scene.0 as f32, scene.1 as f32, s.plain as u32 as f32, alpha_byte(s.fade) as f32],
            count: [sprites.len() as u32, 0, 0, 0],
            clut: std::array::from_fn(|k| std::array::from_fn(|c| table[4 * k + c] as f32)),
            ..Zeroable::zeroed()
        };
        for (k, sp) in sprites.iter().enumerate().take(2 * MAX_LAYERS) {
            u.rects[k] = sp.rect.map(|v| v as f32);
            u.colors[k] = sp.rgba.map(|v| v as f32);
        }
        u
    }
}

/// The pipelines: the source pass into +0x24 and the layers in the scene pass.
pub(crate) struct SosPipelines {
    layout: wgpu::BindGroupLayout,
    layer_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    source: wgpu::RenderPipeline,
    movers: wgpu::RenderPipeline,
    layers: wgpu::RenderPipeline,
}

/// The work texture, the uniform and the source pass's groups: [0] reading the scene target, [1] the cloak's resolve
/// (the frame so far when a cloaked car's view copy redirects the first part's resolve); the layers' group.
pub(crate) struct SosTargets {
    size: (u32, u32),
    buffer: wgpu::Buffer,
    source: wgpu::TextureView,
    groups: Vec<wgpu::BindGroup>,
    layer_group: wgpu::BindGroup,
}

impl SosPipelines {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat, samples: u32) -> SosPipelines {
        // The depth binding is multisampled with the scene's samples (its sample 0 is read).
        let src = include_str!("sos.wgsl");
        let src = if 1 < samples { src.replace("texture_depth_2d", "texture_depth_multisampled_2d") } else { src.to_string() };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sos.wgsl"), source: wgpu::ShaderSource::Wgsl(src.into()) });
        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let samp = wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None };
        // The source pass reads the frame and the depth; the layers (drawn while those are the pass's attachments)
        // only +0x24.
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sos source"),
            entries: &[
                tex(0),
                samp,
                super::uniform_entry(2, wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: 1 < samples },
                    count: None,
                },
            ],
        });
        let layer_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sos layers"),
            entries: &[samp, super::uniform_entry(2, wgpu::ShaderStages::FRAGMENT), tex(4)],
        });
        let source_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sos source"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let layers_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sos layers"), bind_group_layouts: &[Some(&layer_layout)], immediate_size: 0 });
        let make = |label: &str, entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>, write_mask: wgpu::ColorWrites, scene: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(if scene { &layers_layout } else { &source_layout }),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_sos"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                // The layers draw in the scene's pass (its depth attachment, its samples): ZTST ALWAYS
                // (FUN_0052EC98(1)), no z write (FUN_0052EE80(0)).
                depth_stencil: scene.then(|| wgpu::DepthStencilState {
                    format: super::DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: if scene { samples } else { 1 }, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        const MOVER_ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32];
        let movers = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sos-movers"),
            layout: Some(&source_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_sos_mover"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<super::GpuVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                    }),
                    Some(wgpu::VertexBufferLayout { array_stride: MOVER_STRIDE, step_mode: wgpu::VertexStepMode::Instance, attributes: &MOVER_ATTRS }),
                ],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_sos_mover"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALPHA })],
            }),
            multiview_mask: None,
            cache: None,
        });
        // ALPHA 0x44 with As from the shader (As / 0x80), the frame's alpha kept (FBMSK(1, 0)).
        let normal = wgpu::BlendState { color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add }, alpha: wgpu::BlendComponent::REPLACE };
        SosPipelines {
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            source: make("sos-source", "fs_sos_source", wgpu::TextureFormat::Rgba8Unorm, None, wgpu::ColorWrites::ALL, false),
            layers: make("sos-layers", "fs_sos_layer", color_format, Some(normal), wgpu::ColorWrites::COLOR, true),
            movers,
            layout,
            layer_layout,
        }
    }

    /// The work texture and groups for a scene target (`frames`: the views the frame so far can be read from).
    pub fn targets(&self, device: &wgpu::Device, frames: &[&wgpu::TextureView], depth: &wgpu::TextureView, size: (u32, u32)) -> SosTargets {
        let source = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("sos +0x24"),
                size: wgpu::Extent3d { width: SOURCE_SIZE, height: SOURCE_SIZE, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("sos"), size: std::mem::size_of::<SosUniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let groups = frames
            .iter()
            .map(|frame| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("sos"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(frame) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: buffer.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(depth) },
                    ],
                })
            })
            .collect();
        let layer_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sos layers"),
            layout: &self.layer_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&source) },
            ],
        });
        SosTargets { size, buffer, source, groups, layer_group }
    }

    /// The source pass: the frame so far (group `frame`) and the depth into +0x24, then on the plain path the
    /// movers, drawn by `draw` from the buffers it binds.
    pub fn run(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, t: &SosTargets, s: &SosDraw, frame: usize, view_proj: &glam::Mat4, movers: impl FnOnce(&mut wgpu::RenderPass<'_>)) {
        let uniform = SosUniform { view_proj: view_proj.to_cols_array_2d(), ..SosUniform::new(s, t.size) };
        queue.write_buffer(&t.buffer, 0, bytemuck::bytes_of(&uniform));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sos +0x24"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &t.source,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.source);
        pass.set_bind_group(0, &t.groups[frame], &[]);
        pass.draw(0..3, 0..1);
        if s.plain {
            pass.set_pipeline(&self.movers);
            movers(&mut pass);
        }
    }

    /// The layers, in the resumed scene pass: one full-target triangle per sprite, in order.
    pub fn layers(&self, pass: &mut wgpu::RenderPass<'_>, t: &SosTargets, count: u32) {
        pass.set_pipeline(&self.layers);
        pass.set_bind_group(0, &t.layer_group, &[]);
        pass.draw(0..3, 0..count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(weight: f32) -> SosDraw {
        // FUN_001DC108's plain branch with the defaults: step +0x48 + (+0x4C − +0x48) · 1 = 0.03, alpha +0x50 0.269,
        // colours 0.62 / 0.55; the shipped fade range.
        SosDraw {
            plain: true,
            weight,
            scale: 1.0,
            fade: 0.0,
            layers: 5,
            step: 0.03,
            alpha: 0.269,
            centre: [0.0, 0.0],
            color_a: [0.62; 3],
            color_b: [0.55; 3],
            fade_start: 0.006998,
            fade_end: 0.018998,
        }
    }

    #[test]
    fn clut_ramps_between_the_fade_bytes() {
        let t = clut(0.006998, 0.018998);
        // 1 / 255 = 0.0039 is below the start; 2 / 255 = 0.00784 → 0.0704 · 255 = 17.96 → 17; 3 → 101; 4 → 184;
        // 5 / 255 = 0.0196 is past the end.
        assert_eq!(&t[..6], &[0, 0, 17, 101, 184, 255]);
        assert!(t[5..].iter().all(|&v| v == 255));
    }

    #[test]
    fn depth_weight_reads_the_high_byte_of_z16() {
        let t = clut(0.006998, 0.018998);
        // The far plane (depth 1, Z 0) and the clear are not blurred; the near plane (Z 65535) fully.
        assert_eq!(depth_weight(&t, 1.0), 0);
        assert_eq!(depth_weight(&t, 0.0), 255);
        // Near 1, far 1600: Z = 65535 · (1600 − d) / (1599 d). At 40 m Z = 1598 (high byte 6): full; at 80 m Z = 778
        // (3): 101; at 150 m Z = 396 (1): none.
        let depth = |d: f32| 1600.0 * (d - 1.0) / (d * 1599.0);
        assert_eq!(depth_weight(&t, depth(40.0)), 255);
        assert_eq!(depth_weight(&t, depth(80.0)), 101);
        assert_eq!(depth_weight(&t, depth(150.0)), 0);
    }

    #[test]
    fn the_shader_reads_the_same_z_from_the_16_bit_frame_depth() {
        // sos.wgsl takes Z = 65534 − the stored Depth16Unorm value (GU-181, `zbuf::stored_z`): the same Z as the
        // engine depth gives, so the same weight, from the near plane out past the blur's end.
        let t = clut(0.006998, 0.018998);
        let depth = |d: f64| 1600.0 * (d - 1.0) / (d * 1599.0);
        for i in 0..20000 {
            let d = 1.01 + i as f64 * 0.05;
            let x = 65535.0 * depth(d);
            if (x - x.round()).abs() < 0.05 {
                continue;
            }
            let z = crate::zbuf::stored_z(crate::zbuf::stored(depth(d) as f32));
            assert_eq!(z, crate::zbuf::gs_z(depth(d)), "{d}");
            assert_eq!(t[(z >> 8) as usize], depth_weight(&t, depth(d) as f32), "{d}");
        }
        // The clear (stored 65535) is Z 0.
        assert_eq!(crate::zbuf::stored_z(65535), 0);
    }

    #[test]
    fn fan_alpha_rises_from_the_centre_to_0x80_at_the_rim() {
        assert_eq!(fan_alpha(0, 128.0, 128.0), 0);
        assert_eq!(fan_alpha(0, 0.0, 128.0), 128);
        assert_eq!(fan_alpha(0, 192.0, 160.0), 64);
        // The front end's fade 0.1: (25 + 1) >> 1 = 13 at the centre.
        assert_eq!(fan_alpha(alpha_byte(0.1), 128.0, 128.0), 13);
    }

    #[test]
    fn layers_shrink_and_grow_about_the_centre() {
        let s = plain(1.0);
        assert!(s.draws());
        let sp = s.sprites();
        // α_i = 0.269 · (0.8, 0.6, 0.4, 0.2, 0): the fifth layer never draws; two sprites per layer.
        assert_eq!(sp.len(), 8);
        // Layer 1, d = 0.03: the outer corners move 0.03 / √2 towards the centre, the inner ones away.
        let k = 0.03 / 2f32.sqrt();
        let outer0 = ((-1.0 + k + 1.0) * 0.5 * 512.0 * 16.0).floor() as i32;
        assert_eq!(sp[0].rect[0], outer0);
        assert_eq!(sp[1].rect[0], ((-1.0 - k + 1.0) * 0.5 * 512.0 * 16.0).floor() as i32);
        assert!(sp[1].rect[2] > 512 * 16 && sp[0].rect[2] < 512 * 16);
        // Colour lerp(0.55, 0.62, 1 − w) at w = 1: 0.55 · 255 = 140.25 → 140; α_1 = 0.2156 → (54 + 1) >> 1 = 27.
        assert_eq!(sp[0].rgba, [140, 140, 140, 27]);
        assert_eq!(sp[2].rgba[3], alpha_byte(0.269 * 0.6));
    }

    #[test]
    fn layers_follow_the_weight_and_gate() {
        // At w = 0 nothing is drawn (+0x348 · w < 0.001); at a small w only the first layers pass 0.01.
        assert!(!plain(0.0).draws());
        let s = plain(0.1);
        // α = 0.0269 · (0.8, 0.6, 0.4, 0.2): 0.0216, 0.0162, 0.0108 pass, 0.0054 does not.
        assert_eq!(s.sprites().len(), 6);
        // Colour at w = 0.1: 0.55 + 0.07 · 0.9 = 0.613 → 156.
        assert_eq!(s.sprites()[0].rgba[0], 156);
    }

    #[test]
    fn an_off_centre_blur_moves_each_corner_along_its_own_direction() {
        let mut s = plain(1.0);
        s.centre = [0.5, 0.0];
        let sp = s.sprites();
        // Corner (−1, −1) moves along (1.5, 1) / |(1.5, 1)|, corner (1, 1) along (−0.5, −1) / |…|.
        let n0 = (1.5f32 * 1.5 + 1.0).sqrt();
        let x0 = ((-1.0 + 1.5 / n0 * 0.03 + 1.0) * 0.5 * 512.0 * 16.0).floor() as i32;
        assert_eq!(sp[0].rect[0], x0);
        let n3 = (0.25f32 + 1.0).sqrt();
        let y3 = ((1.0 - 1.0 / n3 * 0.03 + 1.0) * 0.5 * 448.0 * 16.0).floor() as i32;
        assert_eq!(sp[0].rect[3], y3);
    }

    #[test]
    fn uniform_packs_the_clut_and_sprites() {
        let u = SosUniform::new(&plain(1.0), (512, 448));
        assert_eq!(u.count[0], 8);
        assert_eq!(u.clut[0], [0.0, 0.0, 17.0, 101.0]);
        assert_eq!(u.clut[1][1], 255.0);
        assert_eq!(u.scene, [512.0, 448.0, 1.0, 0.0]);
        assert_eq!(u.colors[0], [140.0, 140.0, 140.0, 27.0]);
    }
}

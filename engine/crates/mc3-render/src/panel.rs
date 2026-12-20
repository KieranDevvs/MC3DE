//! The front end's menu panel (DAT_00615708, FUN_00203B28): the Flash background and the menus are drawn into an
//! off-screen picture (FUN_00203EB8, cleared to black), which is then drawn on a quad in the world (FUN_00203F78):
//! blend 0x18068 (GS ALPHA 0x68 with FIX 0x80, Cs + Cd), the depth test always passing (state 6, ZTST 1), both faces,
//! vertex colour 0x7F of 0x80. docs/formats/frontend.md "Front-end city camera".

use glam::{Mat4, Vec2, Vec3};
use wgpu::util::DeviceExt;

/// DAT_006156E8: the picture's outer 1 % is not drawn. First and last texture coordinate on both axes.
pub const UV: (f32, f32) = (0.01, 0.99);
/// FUN_00203F78's vertex colour 0x807F7F7F over the GS's 1.0 (0x80).
#[cfg(test)]
const COLOR: f32 = 127.0 / 128.0;

/// The quad's corners in FUN_00203E28's order: top left, bottom left, top right, bottom right.
pub type Corners = [Vec3; 4];

/// FUN_00322210: the corners from a FeView record's TL and BR (the x / z of each point belongs to its vertical edge).
pub fn corners(tl: Vec3, br: Vec3) -> Corners {
    [tl, Vec3::new(tl.x, br.y, tl.z), Vec3::new(br.x, tl.y, br.z), br]
}

/// The point of the picture (0..1 across and down) under a window position given in normalised device coordinates;
/// None behind the camera. Port-only, for the mouse.
pub fn point_at(corners: &Corners, view_proj: Mat4, ndc: Vec2) -> Option<Vec2> {
    let inv = view_proj.inverse();
    let (a, b) = (inv.project_point3(ndc.extend(0.0)), inv.project_point3(ndc.extend(0.5)));
    let (across, down) = (corners[2] - corners[0], corners[1] - corners[0]);
    let n = across.cross(down);
    let t = n.dot(corners[0] - a) / n.dot(b - a);
    if !t.is_finite() || t <= 0.0 {
        return None;
    }
    let p = a + (b - a) * t - corners[0];
    let on = |axis: Vec3| UV.0 + (UV.1 - UV.0) * p.dot(axis) / axis.length_squared();
    Some(Vec2::new(on(across), on(down)))
}

/// The normalised device coordinates of a point of the picture, the inverse of [`point_at`]; for scripted input.
pub fn screen_of(corners: &Corners, view_proj: Mat4, point: Vec2) -> Vec2 {
    let at = (point - Vec2::splat(UV.0)) / (UV.1 - UV.0);
    view_proj.project_point3(corners[0] + (corners[2] - corners[0]) * at.x + (corners[1] - corners[0]) * at.y).truncate()
}

pub struct Panel {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    target: Option<(wgpu::TextureView, wgpu::BindGroup, (u32, u32))>,
    format: wgpu::TextureFormat,
}

impl Panel {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Panel {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("panel.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("panel.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("panel"),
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
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("panel"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        const ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2];
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("panel"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_panel"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 24, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ATTRS })],
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_panel"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState { color: add, alpha: add }),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("panel"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Panel { pipeline, layout, sampler, target: None, format }
    }

    /// The picture, `width` × `height` pixels and cleared to black, to draw the menus into.
    pub fn begin(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32) -> &wgpu::TextureView {
        if self.target.as_ref().is_none_or(|(_, _, size)| *size != (width, height)) {
            let view = device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("panel"),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("panel"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            self.target = Some((view, group, (width, height)));
        }
        let (view, _, _) = self.target.as_ref().unwrap();
        self.pass(device, queue, view, wgpu::LoadOp::Clear(wgpu::Color::BLACK), |_| {});
        view
    }

    fn pass(&self, device: &wgpu::Device, queue: &wgpu::Queue, output: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>, draw: impl FnOnce(&mut wgpu::RenderPass)) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("panel") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("panel"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            draw(&mut pass);
        }
        queue.submit([encoder.finish()]);
    }

    /// Draws the picture `begin` gave on the quad, over the finished world in `output`.
    pub fn draw(&self, device: &wgpu::Device, queue: &wgpu::Queue, output: &wgpu::TextureView, view_proj: Mat4, corners: &Corners) {
        let Some((_, group, _)) = &self.target else { return };
        let (a, b) = UV;
        let vertices: Vec<[f32; 6]> = corners
            .iter()
            .zip([[a, a], [a, b], [b, a], [b, b]])
            .map(|(p, uv)| {
                let c = view_proj * p.extend(1.0);
                [c.x, c.y, c.z, c.w, uv[0], uv[1]]
            })
            .collect();
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("panel"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.pass(device, queue, output, wgpu::LoadOp::Load, |pass| {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..4, 0..1);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_uses_the_vertex_colour() {
        assert!(include_str!("panel.wgsl").contains(&format!("{COLOR}")));
    }

    /// The mouse's way back: a point of the quad, projected, is found again.
    #[test]
    fn a_window_point_finds_its_place_on_the_quad() {
        let quad = corners(Vec3::new(-3.0, 2.0, -10.0), Vec3::new(4.0, -2.0, -14.0));
        assert_eq!(quad[1], Vec3::new(-3.0, -2.0, -10.0));
        assert_eq!(quad[2], Vec3::new(4.0, 2.0, -14.0));
        let vp = Mat4::perspective_rh(1.1, 1.5, 0.5, 600.0) * Mat4::look_at_rh(Vec3::new(1.0, -3.0, 2.0), Vec3::new(0.0, 0.0, -12.0), Vec3::Y);
        for (s, t) in [(0.0, 0.0), (1.0, 1.0), (0.3, 0.8)] {
            let p = quad[0] + (quad[2] - quad[0]) * s + (quad[1] - quad[0]) * t;
            let at = point_at(&quad, vp, vp.project_point3(p).truncate()).unwrap();
            let want = Vec2::new(UV.0 + (UV.1 - UV.0) * s, UV.0 + (UV.1 - UV.0) * t);
            assert!((at - want).length() < 1e-3, "{at} {want}");
            assert!((screen_of(&quad, vp, want) - vp.project_point3(p).truncate()).length() < 1e-4);
        }
        let away = Mat4::perspective_rh(1.1, 1.5, 0.5, 600.0) * Mat4::look_at_rh(Vec3::ZERO, Vec3::Z, Vec3::Y);
        assert_eq!(point_at(&quad, away, Vec2::ZERO), None);
    }
}

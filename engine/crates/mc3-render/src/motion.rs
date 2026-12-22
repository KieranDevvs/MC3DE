//! PC-only (PC-08): the frame's motion for DLSS ([`motion.wgsl`]): per pixel, how far its surface moved since the last
//! frame, from the cameras and from what the caller moved (`set_instances*`) or reshaped (`update_vertices`) for this
//! frame. Nothing is kept or drawn while DLSS is off.

use super::{Batch, DENT_TABLES, GpuModel, GpuVertex, INSTANCE_STRIDE, box_in_frustum, frustum_planes, zbuf};
use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, DVec4, Mat4, Vec3};

pub(crate) const MOTION_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
pub(crate) const DEPTH_COPY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

/// A cut: the camera moved (metres) or turned (cosine) more than this in a frame.
const CUT_DISTANCE: f32 = 12.0;
const CUT_TURN: f32 = 0.8;
/// An instance that moved more than this (metres) was put elsewhere, not moved.
const PLACED: f32 = 12.0;

/// The values given for the last two frames that had any; `at` is the later one's.
pub(crate) struct Track<T> {
    at: u64,
    now: Vec<T>,
    before: Vec<T>,
    buffer: Option<wgpu::Buffer>,
}

impl<T> Default for Track<T> {
    fn default() -> Self {
        Track { at: 0, now: Vec::new(), before: Vec::new(), buffer: None }
    }
}

impl<T: Pod> Track<T> {
    /// Frame `frame`'s values; given again in the same frame, the last ones count.
    pub fn set(&mut self, frame: u64, values: Vec<T>) {
        if self.at != frame {
            std::mem::swap(&mut self.before, &mut self.now);
            self.at = frame;
        }
        self.now = values;
    }

    /// Whether `frame` has values and those before them.
    fn live(&self, frame: u64) -> bool {
        self.at == frame && self.before.len() == self.now.len() && !self.now.is_empty()
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Buffer {
        let data: &[u8] = bytemuck::cast_slice(&self.before);
        let buffer = self.buffer.take().filter(|b| b.size() == data.len() as u64).unwrap_or_else(|| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some("last frame's"), size: data.len() as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
        });
        queue.write_buffer(&buffer, 0, data);
        self.buffer.insert(buffer).clone()
    }
}

/// One view's camera, without the jitter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Camera {
    pub view_proj: Mat4,
    pub sky_view_proj: Mat4,
    pub eye: Vec3,
}

impl Camera {
    pub fn of(f: &super::Frame) -> Camera {
        Camera { view_proj: f.view_proj, sky_view_proj: f.sky_view_proj, eye: f.camera_pos }
    }

    /// Whether `self` does not follow from `last`: another shot, not a movement.
    pub fn cut(&self, last: &Camera) -> bool {
        let forward = |c: &Camera| c.view_proj.row(3).truncate().normalize_or_zero();
        CUT_DISTANCE < self.eye.distance(last.eye) || forward(self).dot(forward(last)) < CUT_TURN
    }

    /// The matrix for points relative to the eye.
    fn relative(&self) -> DMat4 {
        self.view_proj.as_dmat4() * DMat4::from_translation(self.eye.as_dvec3())
    }
}

/// `m` with its picture moved by `offset` in clip units (x right, y up).
pub(crate) fn shifted(m: Mat4, offset: [f32; 2]) -> Mat4 {
    let mut cols = m.to_cols_array_2d();
    for c in &mut cols {
        c[0] += offset[0] * c[3];
        c[1] += offset[1] * c[3];
    }
    Mat4::from_cols_array_2d(&cols)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    b0: [f32; 4],
    bx: [f32; 4],
    by: [f32; 4],
    back: [[f32; 4]; 4],
    back_sky: [[f32; 4]; 4],
    drawn: [[f32; 4]; 4],
    now: [[f32; 4]; 4],
    before: [[f32; 4]; 4],
    eye: [f32; 4],
    eye_before: [f32; 4],
    rect: [f32; 4],
    depth: [f32; 4],
    car_dent: [[f32; 4]; DENT_TABLES * 4],
}

impl Uniform {
    fn new(now: &Camera, before: &Camera, offset: [f32; 2], rect: [f32; 4], car_dent: [[f32; 4]; DENT_TABLES * 4]) -> Uniform {
        // The stored depth's matrix, about the eye (enhance.rs has the same rays).
        let stored = Camera { view_proj: zbuf::frame_depth(now.view_proj), ..*now }.relative();
        let inv = stored.inverse();
        let at = |x: f64, y: f64, d: f64| inv * DVec4::new(x, y, d, 1.0);
        let ray = |x, y| -> DVec3 { at(x, y, 0.5).truncate() };
        let b0 = ray(0.0, 0.0);
        let row = |v: DVec3| v.as_vec3().extend(0.0).to_array();
        let cols = |m: DMat4| m.as_mat4().to_cols_array_2d();
        let step = (now.eye.as_dvec3() - before.eye.as_dvec3()).extend(0.0);
        let mut back = before.relative();
        back.w_axis += back * step;
        Uniform {
            b0: row(b0),
            bx: row(ray(1.0, 0.0) - b0),
            by: row(ray(0.0, 1.0) - b0),
            back: cols(back),
            back_sky: before.sky_view_proj.to_cols_array_2d(),
            drawn: zbuf::frame_depth(shifted(now.view_proj, offset)).to_cols_array_2d(),
            now: cols(now.relative()),
            before: cols(before.relative()),
            eye: now.eye.extend(0.0).to_array(),
            eye_before: before.eye.extend(0.0).to_array(),
            rect,
            depth: [at(0.0, 0.0, 0.0).w as f32, at(0.0, 0.0, 1.0).w as f32, offset[0], offset[1]],
            car_dent,
        }
    }
}

/// What the pass writes: the motion and a colour-format copy of the depth.
pub(crate) struct MotionTargets {
    pub motion: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

pub(crate) struct MotionPipelines {
    layout: wgpu::BindGroupLayout,
    still: wgpu::RenderPipeline,
    moving: wgpu::RenderPipeline,
}

impl MotionPipelines {
    pub fn new(device: &wgpu::Device) -> MotionPipelines {
        let shader = device.create_shader_module(wgpu::include_wgsl!("motion.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("motion"),
            entries: &[
                super::uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("motion"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let make = |label, vertex, fragment, buffers: &[Option<wgpu::VertexBufferLayout<'_>>], depth: bool| {
            let target = |format, write_mask| Some(wgpu::ColorTargetState { format, blend: None, write_mask });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vertex), compilation_options: Default::default(), buffers },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[target(MOTION_FORMAT, wgpu::ColorWrites::ALL), target(DEPTH_COPY_FORMAT, if depth { wgpu::ColorWrites::ALL } else { wgpu::ColorWrites::empty() })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let vertex = std::mem::size_of::<GpuVertex>() as u64;
        let at = |format, offset: usize, shader_location| wgpu::VertexAttribute { format, offset: offset as u64, shader_location };
        use wgpu::VertexFormat as F;
        let position = [at(F::Float32x3, std::mem::offset_of!(GpuVertex, position), 0), at(F::Float32x4, std::mem::offset_of!(GpuVertex, dent), 1)];
        let last = [at(F::Float32x3, std::mem::offset_of!(GpuVertex, position), 2)];
        let instance = [at(F::Float32x4, 0, 3), at(F::Float32x4, 16, 4), at(F::Float32x4, 32, 5), at(F::Float32x4, 48, 6), at(F::Float32, 80, 7)];
        let instance_before = [at(F::Float32x4, 0, 8), at(F::Float32x4, 16, 9), at(F::Float32x4, 32, 10), at(F::Float32x4, 48, 11)];
        let buffers = [
            Some(wgpu::VertexBufferLayout { array_stride: vertex, step_mode: wgpu::VertexStepMode::Vertex, attributes: &position }),
            Some(wgpu::VertexBufferLayout { array_stride: vertex, step_mode: wgpu::VertexStepMode::Vertex, attributes: &last }),
            Some(wgpu::VertexBufferLayout { array_stride: INSTANCE_STRIDE, step_mode: wgpu::VertexStepMode::Instance, attributes: &instance }),
            Some(wgpu::VertexBufferLayout { array_stride: 64, step_mode: wgpu::VertexStepMode::Instance, attributes: &instance_before }),
        ];
        MotionPipelines { still: make("motion", "vs_full", "fs_still", &[], true), moving: make("motion of the moving", "vs_moving", "fs_moving", &buffers, false), layout }
    }

    pub fn targets(&self, device: &wgpu::Device, depth: &wgpu::TextureView, (width, height): (u32, u32)) -> MotionTargets {
        let target = |label, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("motion"), size: std::mem::size_of::<Uniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("motion"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) }],
        });
        MotionTargets { motion: target("motion", MOTION_FORMAT), depth: target("depth copy", DEPTH_COPY_FORMAT), buffer, group }
    }

    /// One view's motion, after its scene; `offset` is the jitter in clip units, `frame` the renderer's count.
    #[allow(clippy::too_many_arguments)]
    pub fn run<'a>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        t: &MotionTargets,
        models: impl Iterator<Item = &'a GpuModel>,
        now: &Camera,
        before: &Camera,
        offset: [f32; 2],
        viewport: Option<[f32; 4]>,
        view: usize,
        car_dent: [[f32; 4]; DENT_TABLES * 4],
        frame: u64,
    ) {
        let size = t.motion.texture();
        let rect = viewport.unwrap_or([0.0, 0.0, size.width() as f32, size.height() as f32]);
        queue.write_buffer(&t.buffer, 0, bytemuck::bytes_of(&Uniform::new(now, before, offset, rect, car_dent)));
        let load = if view == 0 { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
        let target = |view| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("motion"),
            color_attachments: &[target(&t.motion), target(&t.depth)],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let [x, y, w, h] = rect;
        pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
        pass.set_bind_group(0, &t.group, &[]);
        pass.set_pipeline(&self.still);
        pass.draw(0..3, 0..1);
        pass.set_viewport(x, y, w, h, 0.0, 1.0);
        pass.set_pipeline(&self.moving);
        let planes = frustum_planes(&now.view_proj);
        for model in models {
            let mut track = model.track.borrow_mut();
            if !track.live(frame) {
                continue;
            }
            let t = &mut *track;
            for (now, before) in t.now.iter().zip(&mut t.before) {
                if PLACED < now.w_axis.distance(before.w_axis) {
                    *before = *now;
                }
            }
            let reshaped = |b: &Batch| model.primitives[b.primitive].track.borrow().live(frame);
            if track.now == track.before && !model.batches.iter().any(reshaped) {
                continue;
            }
            let matrices = track.upload(device, queue);
            pass.set_vertex_buffer(2, model.instance_buffer.slice(..));
            pass.set_vertex_buffer(3, matrices.slice(..));
            for batch in &model.batches {
                let shape = reshaped(batch);
                let moved = |k: u32| shape || track.now[k as usize] != track.before[k as usize];
                if !batch.instances.clone().any(moved) || !box_in_frustum(&planes, batch.bounds.get()) {
                    continue;
                }
                let prim = &model.primitives[batch.primitive];
                let last = if shape { prim.track.borrow_mut().upload(device, queue) } else { prim.vertices.clone() };
                pass.set_vertex_buffer(0, prim.vertices.slice(..));
                pass.set_vertex_buffer(1, last.slice(..));
                pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
                let mut k = batch.instances.start;
                while k < batch.instances.end {
                    let start = k;
                    while k < batch.instances.end && moved(k) {
                        k += 1;
                    }
                    if start < k {
                        pass.draw_indexed(0..prim.index_count, 0, start..k);
                    }
                    k += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(eye: Vec3, forward: Vec3) -> Camera {
        let proj = Mat4::perspective_rh(1.0, 16.0 / 9.0, 0.3, 2000.0);
        Camera { view_proj: proj * Mat4::look_to_rh(eye, forward, Vec3::Y), sky_view_proj: proj * Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y), eye }
    }

    /// `fs_still`'s way back, on the CPU: where the point seen at `ndc` in the stored depth was in the last frame.
    fn back(u: &Uniform, ndc: [f32; 2], stored: f32) -> [f32; 2] {
        let v = |r: [f32; 4]| Vec3::new(r[0], r[1], r[2]);
        let ray = v(u.b0) + ndc[0] * v(u.bx) + ndc[1] * v(u.by);
        let p = Mat4::from_cols_array_2d(&u.back) * (ray / (u.depth[0] + (u.depth[1] - u.depth[0]) * stored)).extend(1.0);
        [p.x / p.w, p.y / p.w]
    }

    /// Far from the origin, as the cities are, a still point is led to where the last camera saw it.
    #[test]
    fn a_still_point_leads_to_its_last_place() {
        let last = camera(Vec3::new(1500.0, 12.0, -2300.0), Vec3::new(0.3, -0.05, -1.0));
        let now = camera(Vec3::new(1500.4, 12.05, -2301.1), Vec3::new(0.33, -0.05, -1.0));
        let u = Uniform::new(&now, &last, [0.0; 2], [0.0, 0.0, 1280.0, 720.0], [[0.0; 4]; DENT_TABLES * 4]);
        for d in [Vec3::new(3.0, -1.0, -8.0), Vec3::new(20.0, 5.0, -60.0), Vec3::new(-30.0, 40.0, -300.0)] {
            let at = |c: &Camera, m: Mat4| {
                let p = (m.as_dmat4() * DMat4::from_translation(c.eye.as_dvec3())) * (now.eye.as_dvec3() + d.as_dvec3() - c.eye.as_dvec3()).extend(1.0);
                (p.truncate() / p.w).as_vec3()
            };
            let (here, there) = (at(&now, now.view_proj), at(&last, last.view_proj));
            let stored = at(&now, zbuf::frame_depth(now.view_proj)).z;
            let found = back(&u, [here.x, here.y], stored);
            // In pixels.
            assert!((found[0] - there.x).abs() * 640.0 < 0.1 && (found[1] - there.y).abs() * 360.0 < 0.1, "{d}: {found:?}, not {there}");
        }
    }

    #[test]
    fn a_cut_is_not_a_movement() {
        let at = camera(Vec3::ZERO, Vec3::NEG_Z);
        assert!(!at.cut(&at));
        // 100 m/s at 30 frames a second, turning.
        assert!(!camera(Vec3::new(0.0, 0.0, -3.4), Vec3::new(0.1, 0.0, -1.0)).cut(&at));
        // Looking back, and another place.
        assert!(camera(Vec3::ZERO, Vec3::Z).cut(&at));
        assert!(camera(Vec3::new(40.0, 0.0, 0.0), Vec3::NEG_Z).cut(&at));
    }

    #[test]
    fn the_jitter_moves_the_picture_alone() {
        let m = camera(Vec3::new(5.0, 2.0, 1.0), Vec3::new(0.2, 0.0, -1.0)).view_proj;
        let p = Vec3::new(8.0, 1.0, -30.0);
        let (a, b) = (m.project_point3(p), shifted(m, [0.01, -0.02]).project_point3(p));
        assert!((b - a - Vec3::new(0.01, -0.02, 0.0)).abs().max_element() < 1e-5, "{a} {b}");
    }
}

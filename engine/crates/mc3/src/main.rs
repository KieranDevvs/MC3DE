//! MC3DE engine entry point.
//!
//! ```text
//! mc3 <scene.glb> [--backend vulkan|dx12|gl|metal] [--cam x,y,z,yaw,pitch] [--shot out.png] [--size 1280x720]
//! ```
//! Controls: WASD move, Q/E down/up, hold right mouse to look, Shift = fast, Esc = quit, P = print camera.
//! `--shot` renders one frame offscreen to a PNG and exits (no window).

use anyhow::{Context, Result, bail};
use glam::{Mat4, Vec3};
use mc3_assets::Scene;
use mc3_render::Renderer;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

struct Args {
    scene: String,
    backends: wgpu::Backends,
    camera: Option<FlyCamera>,
    shot: Option<String>,
    size: (u32, u32),
}

fn parse_args() -> Result<Args> {
    let mut args = std::env::args().skip(1);
    let mut out = Args { scene: String::new(), backends: wgpu::Backends::PRIMARY, camera: None, shot: None, size: (1280, 720) };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--backend" => {
                out.backends = match args.next().as_deref() {
                    Some("vulkan") => wgpu::Backends::VULKAN,
                    Some("dx12") => wgpu::Backends::DX12,
                    Some("gl") => wgpu::Backends::GL,
                    Some("metal") => wgpu::Backends::METAL,
                    other => bail!("unknown backend {other:?}"),
                }
            }
            "--cam" => {
                let v: Vec<f32> = args.next().context("--cam x,y,z,yaw,pitch")?.split(',').map(str::parse).collect::<Result<_, _>>()?;
                out.camera = Some(FlyCamera { position: Vec3::new(v[0], v[1], v[2]), yaw: v[3], pitch: v[4] });
            }
            "--shot" => out.shot = args.next(),
            "--size" => {
                let s = args.next().context("--size WxH")?;
                let (w, h) = s.split_once('x').context("--size WxH")?;
                out.size = (w.parse()?, h.parse()?);
            }
            _ if out.scene.is_empty() => out.scene = a,
            other => bail!("unexpected argument {other}"),
        }
    }
    if out.scene.is_empty() {
        bail!("usage: mc3 <scene.glb> [--backend vulkan|dx12|gl] [--cam x,y,z,yaw,pitch] [--shot out.png] [--size WxH]");
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug)]
struct FlyCamera {
    position: Vec3,
    yaw: f32,   // radians, 0 = looking down -Z
    pitch: f32, // radians, positive = up
}

impl FlyCamera {
    fn forward(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), -self.yaw.cos() * self.pitch.cos())
    }

    fn view_proj(&self, aspect: f32) -> Mat4 {
        perspective_rh(60f32.to_radians(), aspect, 0.5, 20000.0) * look_to_rh(self.position, self.forward(), Vec3::Y)
    }

    /// A starting view: above the scene's centre, looking across it.
    fn overview(scene: &Scene) -> Self {
        let (lo, hi) = scene.bounds();
        let centre = (lo + hi) * 0.5;
        let extent = (hi - lo).length().max(1.0);
        FlyCamera { position: centre + Vec3::new(0.0, extent * 0.25, extent * 0.45), yaw: 0.0, pitch: -0.45 }
    }
}

/// Right-handed view matrix looking along `dir`.
fn look_to_rh(eye: Vec3, dir: Vec3, up: Vec3) -> Mat4 {
    let f = dir.normalize();
    let s = f.cross(up).normalize();
    let u = s.cross(f);
    Mat4::from_cols(
        glam::Vec4::new(s.x, u.x, -f.x, 0.0),
        glam::Vec4::new(s.y, u.y, -f.y, 0.0),
        glam::Vec4::new(s.z, u.z, -f.z, 0.0),
        glam::Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    )
}

/// Right-handed perspective projection with a 0..1 depth range (wgpu/D3D/Vulkan convention).
fn perspective_rh(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let h = 1.0 / (fov_y * 0.5).tan();
    let r = far / (near - far);
    Mat4::from_cols(
        glam::Vec4::new(h / aspect, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, h, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, r, -1.0),
        glam::Vec4::new(0.0, 0.0, r * near, 0.0),
    )
}

async fn gpu(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: surface,
            apply_limit_buckets: false,
        })
        .await
        .context("no suitable GPU adapter")?;
    let info = adapter.get_info();
    log::info!("adapter: {} ({:?})", info.name, info.backend);
    let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor::default()).await?;
    Ok((adapter, device, queue))
}

fn screenshot(args: &Args, scene: &Scene) -> Result<()> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: args.backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let (adapter, device, queue) = pollster::block_on(gpu(&instance, None))?;
    let renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, scene)?;
    let camera = args.camera.unwrap_or_else(|| FlyCamera::overview(scene));
    let (w, h) = args.size;
    let pixels = mc3_render::render_offscreen(&device, &queue, &renderer, w, h, camera.view_proj(w as f32 / h as f32))?;
    let path = args.shot.as_deref().unwrap();
    image::save_buffer(path, &pixels, w, h, image::ColorType::Rgba8)?;
    println!(
        "{} ({:?}): {} instances, {} triangles, {} draw calls -> {path}",
        adapter.get_info().name,
        adapter.get_info().backend,
        scene.instances.len(),
        scene.triangle_count(),
        renderer.draw_calls()
    );
    Ok(())
}

struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth: wgpu::TextureView,
    renderer: Renderer,
}

struct App {
    args: Args,
    scene: Scene,
    gfx: Option<Gfx>,
    camera: FlyCamera,
    keys: HashSet<KeyCode>,
    looking: bool,
    last: Instant,
}

impl App {
    fn init(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let window = Arc::new(event_loop.create_window(
            Window::default_attributes()
                .with_title("Midnight Club 3: DUB Edition Remix (MC3DE engine)")
                .with_inner_size(winit::dpi::PhysicalSize::new(self.args.size.0, self.args.size.1)),
        )?);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: self.args.backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let surface = instance.create_surface(window.clone())?;
        let (adapter, device, queue) = pollster::block_on(gpu(&instance, Some(&surface)))?;
        let size = window.inner_size();
        let mut config = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).context("surface unsupported")?;
        // Prefer a non-sRGB format: the PS2 output is not gamma-converted.
        if let Some(f) = surface.get_capabilities(&adapter).formats.into_iter().find(|f| !f.is_srgb()) {
            config.format = f;
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let renderer = Renderer::new(&device, &queue, config.format, &self.scene)?;
        let depth = mc3_render::create_depth(&device, config.width, config.height);
        window.set_title(&format!(
            "MC3DE engine — {} ({:?}) — {} instances, {} triangles",
            adapter.get_info().name,
            adapter.get_info().backend,
            self.scene.instances.len(),
            self.scene.triangle_count()
        ));
        self.gfx = Some(Gfx { window, surface, device, queue, config, depth, renderer });
        Ok(())
    }

    fn update(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        let speed = if self.keys.contains(&KeyCode::ShiftLeft) { 400.0 } else { 60.0 } * dt;
        let forward = self.camera.forward();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let mut v = Vec3::ZERO;
        for (key, dir) in [
            (KeyCode::KeyW, forward),
            (KeyCode::KeyS, -forward),
            (KeyCode::KeyD, right),
            (KeyCode::KeyA, -right),
            (KeyCode::KeyE, Vec3::Y),
            (KeyCode::KeyQ, -Vec3::Y),
        ] {
            if self.keys.contains(&key) {
                v += dir;
            }
        }
        self.camera.position += v.normalize_or_zero() * speed;
    }

    fn draw(&mut self) {
        let Some(g) = &mut self.gfx else { return };
        let frame = match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                g.surface.configure(&g.device, &g.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let aspect = g.config.width as f32 / g.config.height.max(1) as f32;
        g.renderer.render(&g.device, &g.queue, &view, &g.depth, self.camera.view_proj(aspect));
        g.queue.present(frame);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_none() {
            if let Err(e) = self.init(event_loop) {
                eprintln!("init failed: {e:#}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.gfx {
                    g.config.width = size.width.max(1);
                    g.config.height = size.height.max(1);
                    g.surface.configure(&g.device, &g.config);
                    g.depth = mc3_render::create_depth(&g.device, g.config.width, g.config.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if code == KeyCode::Escape {
                                event_loop.exit();
                            }
                            if code == KeyCode::KeyP {
                                let c = self.camera;
                                println!("--cam {:.1},{:.1},{:.1},{:.3},{:.3}", c.position.x, c.position.y, c.position.z, c.yaw, c.pitch);
                            }
                            self.keys.insert(code);
                        }
                        ElementState::Released => {
                            self.keys.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::MouseInput { button: MouseButton::Right, state, .. } => self.looking = state == ElementState::Pressed,
            WindowEvent::RedrawRequested => {
                self.update();
                self.draw();
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: winit::event::DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.looking {
                self.camera.yaw += delta.0 as f32 * 0.003;
                self.camera.pitch = (self.camera.pitch - delta.1 as f32 * 0.003).clamp(-1.5, 1.5);
            }
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn")).init();
    let args = parse_args()?;
    let t = Instant::now();
    let scene = Scene::load(&args.scene)?;
    log::info!(
        "{}: {} meshes, {} materials, {} textures, {} instances, {} triangles ({:.1}s)",
        args.scene,
        scene.meshes.len(),
        scene.materials.len(),
        scene.textures.len(),
        scene.instances.len(),
        scene.triangle_count(),
        t.elapsed().as_secs_f32()
    );
    let (lo, hi) = scene.bounds();
    log::info!("bounds {lo:.0} .. {hi:.0}");
    if args.shot.is_some() {
        return screenshot(&args, &scene);
    }
    let camera = args.camera.unwrap_or_else(|| FlyCamera::overview(&scene));
    let mut app = App { args, scene, gfx: None, camera, keys: HashSet::new(), looking: false, last: Instant::now() };
    EventLoop::new()?.run_app(&mut app)?;
    Ok(())
}

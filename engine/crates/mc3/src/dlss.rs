//! PC-only (PC-08): DLSS and DLAA on the game's side: the GPU it can run on, and `--dlss-check`, which measures it.

use crate::settings::{self, DlssMode};
use anyhow::{Context, Result};
use mc3_render::Renderer;
use std::sync::Mutex;

/// The adapter and device of a session that can start DLSS, and the SDK once an option asked for it.
struct Support {
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    sdk: Option<mc3_dlss::Sdk>,
}

static SUPPORT: Mutex<Option<Support>> = Mutex::new(None);

/// NVIDIA's PCI vendor number.
const NVIDIA: u32 = 0x10DE;

/// The session's instance: on Vulkan with an NVIDIA GPU, one DLSS can start on (nothing of it runs until an option asks
/// for it), else an ordinary one.
pub fn instance(backends: wgpu::Backends) -> wgpu::Instance {
    if backends.contains(wgpu::Backends::VULKAN)
        && let Some(i) = mc3_dlss::instance()
    {
        let adapters = pollster::block_on(i.enumerate_adapters(wgpu::Backends::VULKAN));
        // With another maker's GPU beside it, the ordinary choice stands.
        let mut gpus = adapters.iter().map(|a| a.get_info()).filter(|a| a.device_type == wgpu::DeviceType::DiscreteGpu).peekable();
        if gpus.peek().is_some() && gpus.all(|a| a.vendor == NVIDIA) {
            return i;
        }
    }
    wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() })
}

/// `adapter`'s device: one DLSS can start on where it can.
pub async fn device(adapter: &wgpu::Adapter, desc: &wgpu::DeviceDescriptor<'_>) -> Result<(wgpu::Device, wgpu::Queue)> {
    if let Some(d) = dlss_device(adapter, desc) {
        return Ok(d);
    }
    Ok(adapter.request_device(desc).await?)
}

fn dlss_device(adapter: &wgpu::Adapter, desc: &wgpu::DeviceDescriptor<'_>) -> Option<(wgpu::Device, wgpu::Queue)> {
    let mut support = SUPPORT.lock().unwrap();
    *support = None;
    if adapter.get_info().vendor == NVIDIA && adapter.get_info().backend == wgpu::Backend::Vulkan {
        let desc = wgpu::DeviceDescriptor { required_features: desc.required_features | adapter.features() & wgpu::Features::BGRA8UNORM_STORAGE, ..desc.clone() };
        if let Some((device, queue)) = mc3_dlss::request_device(adapter, &desc) {
            *support = Some(Support { adapter: adapter.clone(), device: device.clone(), sdk: None });
            settings::set_dlss_available(true);
            return Some((device, queue));
        }
    }
    settings::set_dlss_available(false);
    None
}

/// Takes the settings' mode up in `renderer`, for the next `create_targets`; starts the SDK the first time.
pub fn set(renderer: &mut Renderer, s: &settings::Settings) {
    let mut support = SUPPORT.lock().unwrap();
    let (Some(mode), Some(x)) = (s.dlss_mode(), &mut *support) else {
        if let Some(x) = &*support {
            renderer.use_dlss(&x.device, None);
        }
        return;
    };
    if x.sdk.is_none() {
        x.sdk = mc3_dlss::Sdk::new(&x.adapter, &x.device);
        if x.sdk.is_none() {
            settings::set_dlss_available(false);
        }
    }
    renderer.use_dlss(&x.device, x.sdk.as_ref().map(|sdk| (sdk, mode)));
}

impl DlssMode {
    pub const ALL: [DlssMode; 6] = [DlssMode::Off, DlssMode::Dlaa, DlssMode::Quality, DlssMode::Balanced, DlssMode::Performance, DlssMode::UltraPerformance];

    pub fn name(self) -> &'static str {
        ["Off", "DLAA", "Quality", "Balanced", "Performance", "Ultra Performance"][self as usize]
    }

    pub fn mode(self) -> Option<mc3_dlss::Mode> {
        use mc3_dlss::Mode as M;
        [None, Some(M::Dlaa), Some(M::Quality), Some(M::Balanced), Some(M::Performance), Some(M::UltraPerformance)][self as usize]
    }
}

/// A texture's texels, `size` bytes each, tightly packed.
fn read(device: &wgpu::Device, queue: &wgpu::Queue, t: &wgpu::Texture, size: u32) -> Result<Vec<u8>> {
    let (w, h) = (t.width(), t.height());
    let row = (w * size).next_multiple_of(256);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("read"), size: u64::from(row * h), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut e = device.create_command_encoder(&Default::default());
    e.copy_texture_to_buffer(t.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, t.size());
    queue.submit([e.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).context("device poll")?;
    let data = buffer.slice(..).get_mapped_range()?;
    Ok((0..h as usize).flat_map(|y| data[y * row as usize..][..(w * size) as usize].to_vec()).collect())
}

fn half(b: &[u8]) -> f32 {
    let v = u16::from_le_bytes([b[0], b[1]]);
    let (s, e, m) = (if v >> 15 == 1 { -1.0 } else { 1.0 }, i32::from(v >> 10 & 31), f32::from(v & 1023));
    s * if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
}

/// One picture of the check: RGB 0..255.
struct Picture {
    w: usize,
    h: usize,
    rgb: Vec<[f32; 3]>,
}

impl Picture {
    /// `bytes` (RGBA) with each `n` x `n` block averaged.
    fn new(bytes: &[u8], w: usize, h: usize, n: usize) -> Picture {
        let (ow, oh) = (w / n, h / n);
        let rgb = (0..ow * oh)
            .map(|k| {
                let mut c = [0.0; 3];
                for y in 0..n {
                    for x in 0..n {
                        let p = ((k / ow * n + y) * w + k % ow * n + x) * 4;
                        for (c, b) in c.iter_mut().zip(&bytes[p..]) {
                            *c += f32::from(*b);
                        }
                    }
                }
                c.map(|v| v / (n * n) as f32)
            })
            .collect();
        Picture { w: ow, h: oh, rgb }
    }

    /// Bilinear at pixel centre coordinates.
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let (x, y) = (x.clamp(0.0, (self.w - 1) as f32), y.clamp(0.0, (self.h - 1) as f32));
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let p = |i: usize, j: usize| self.rgb[j.min(self.h - 1) * self.w + i.min(self.w - 1)];
        std::array::from_fn(|c| (p(i, j)[c] * (1.0 - fx) + p(i + 1, j)[c] * fx) * (1.0 - fy) + (p(i, j + 1)[c] * (1.0 - fx) + p(i + 1, j + 1)[c] * fx) * fy)
    }

    fn save(&self, path: &std::path::Path) -> Result<()> {
        let bytes: Vec<u8> = self.rgb.iter().flatten().map(|v| v.round() as u8).collect();
        image::save_buffer(path, &bytes, self.w as u32, self.h as u32, image::ExtendedColorType::Rgb8).with_context(|| path.display().to_string())
    }
}

fn difference(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f32>() / 3.0
}

/// `--dlss-check N DIR`: N frames of the running scene through DLSS; the last ones are also drawn with 16 samples a
/// pixel and without DLSS. Prints how far the motion carries the last sampled frame onto the next (which tests the
/// motion alone; at DLAA only, where it is as large as the picture), and each picture's distance from the sampled one,
/// and leaves the last frames' pictures in DIR.
pub fn check(renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue, s: &settings::Settings, (w, h): (u32, u32), frames: u32, dir: &std::path::Path, mut step: impl FnMut(&mut Renderer) -> mc3_render::Frame) -> Result<()> {
    const N: u32 = 4;
    mc3_assets::fs::create_dir_all(dir)?;
    let target = |w, h| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dlss check"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: renderer.color_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let (out, large) = (target(w, h), target(w * N, h * N));
    let targets = renderer.create_targets(device, w, h);
    anyhow::ensure!(targets.motion().is_some(), "DLSS is not on: see --dlss");
    let plain_settings = settings::Settings { dlss: DlssMode::Off, ..s.clone() };
    set(renderer, &plain_settings);
    let (plain, sampled) = (renderer.create_targets(device, w, h), renderer.create_targets(device, w * N, h * N));
    set(renderer, s);
    let measured = 8.min(frames);
    let mut last: Option<Picture> = None;
    let mut sums = [0.0f64; 4];
    let mut pairs = 0.0;
    for n in 0..frames {
        let frame = step(renderer);
        renderer.render(device, queue, &out.create_view(&Default::default()), &targets, &frame);
        if n + measured < frames {
            device.poll(wgpu::PollType::wait_indefinitely()).context("device poll")?;
            continue;
        }
        let upscaled = Picture::new(&read(device, queue, &out, 4)?, w as usize, h as usize, 1);
        let t = targets.motion().context("motion")?;
        let motion: Vec<[f32; 2]> = read(device, queue, t, 4)?.chunks_exact(4).map(|b| [half(b), half(&b[2..])]).collect();
        renderer.render(device, queue, &out.create_view(&Default::default()), &plain, &frame);
        let single = Picture::new(&read(device, queue, &out, 4)?, w as usize, h as usize, 1);
        renderer.render(device, queue, &large.create_view(&Default::default()), &sampled, &frame);
        let truth = Picture::new(&read(device, queue, &large, 4)?, (w * N) as usize, (h * N) as usize, N as usize);
        let mean = |f: &dyn Fn(usize) -> f32| (0..truth.rgb.len()).map(|k| f64::from(f(k))).sum::<f64>() / truth.rgb.len() as f64;
        sums[0] += mean(&|k| difference(upscaled.rgb[k], truth.rgb[k]));
        sums[1] += mean(&|k| difference(single.rgb[k], truth.rgb[k]));
        if let Some(before) = &last
            && motion.len() == truth.rgb.len()
        {
            let place = |k: usize| ((k % w as usize) as f32, (k / w as usize) as f32);
            sums[2] += mean(&|k| difference(before.rgb[k], truth.rgb[k]));
            let warped = Picture { w: truth.w, h: truth.h, rgb: (0..truth.rgb.len()).map(|k| before.at(place(k).0 + motion[k][0], place(k).1 + motion[k][1])).collect() };
            sums[3] += mean(&|k| difference(warped.rgb[k], truth.rgb[k]));
            pairs += 1.0;
            let gap = Picture { w: truth.w, h: truth.h, rgb: (0..truth.rgb.len()).map(|k| std::array::from_fn(|c| ((warped.rgb[k][c] - truth.rgb[k][c]).abs() * 4.0).min(255.0))).collect() };
            gap.save(&dir.join(format!("{n:03}_motion_error.png")))?;
        }
        let gap = Picture { w: truth.w, h: truth.h, rgb: (0..truth.rgb.len()).map(|k| std::array::from_fn(|c| ((upscaled.rgb[k][c] - truth.rgb[k][c]).abs() * 4.0).min(255.0))).collect() };
        gap.save(&dir.join(format!("{n:03}_error.png")))?;
        for (name, p) in [("dlss", &upscaled), ("off", &single), ("16x", &truth)] {
            p.save(&dir.join(format!("{n:03}_{name}.png")))?;
        }
        if n + 1 == frames {
            let speed = |k: usize| std::array::from_fn(|c| if c < 2 { motion.get(k).map_or(0.0, |m| (128.0 + 4.0 * m[c]).clamp(0.0, 255.0)) } else { 128.0 });
            if motion.len() == truth.rgb.len() {
                Picture { w: truth.w, h: truth.h, rgb: (0..truth.rgb.len()).map(speed).collect() }.save(&dir.join("motion.png"))?;
            }
        }
        last = Some(truth);
    }
    let m = f64::from(measured);
    println!("dlss check at {w}x{h}, {}: mean difference from 16 samples a pixel (0..255): with DLSS {:.3}, without {:.3}", s.dlss.name(), sums[0] / m, sums[1] / m);
    if 0.0 < pairs {
        println!("  the last frame against this one: as it was {:.3}, moved by the motion {:.3}", sums[2] / pairs, sums[3] / pairs);
    }
    Ok(())
}

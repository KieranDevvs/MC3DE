//! The calls into the shim (ngx.c).

use super::{Inputs, Mode, PRESET};
use ash::vk;
use std::ffi::{CStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::Arc;
use wgpu::hal::api::Vulkan;

#[repr(C)]
struct Paths {
    data: *const u16,
    dll: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Image {
    view: vk::ImageView,
    image: vk::Image,
    format: i32,
    width: u32,
    height: u32,
    write: u32,
}

unsafe extern "C" {
    fn mc3_ngx_extensions(p: *const Paths, instance: vk::Instance, device: vk::PhysicalDevice, count: *mut u32, list: *mut *mut vk::ExtensionProperties) -> u32;
    fn mc3_ngx_init(p: *const Paths, instance: vk::Instance, physical: vk::PhysicalDevice, device: vk::Device, gipa: vk::PFN_vkGetInstanceProcAddr, gdpa: vk::PFN_vkGetDeviceProcAddr) -> u32;
    fn mc3_ngx_shutdown(device: vk::Device);
    fn mc3_ngx_optimal(w: u32, h: u32, mode: i32, rw: *mut u32, rh: *mut u32) -> u32;
    fn mc3_ngx_create(cmd: vk::CommandBuffer, rw: u32, rh: u32, w: u32, h: u32, mode: i32, preset: u32, handle: *mut *mut c_void) -> u32;
    fn mc3_ngx_evaluate(cmd: vk::CommandBuffer, handle: *mut c_void, images: *const Image, jx: f32, jy: f32, reset: i32, ms: f32) -> u32;
    fn mc3_ngx_release(handle: *mut c_void) -> u32;
}

/// NVSDK_NGX_Result's success.
fn check(r: u32, what: &str) -> Result<(), String> {
    if r == 1 { Ok(()) } else { Err(format!("{what}: NGX result {r:#x}")) }
}

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

/// Calls `f` with NGX's paths; None without the DLL beside the executable.
fn with_paths<T>(f: impl FnOnce(&Paths) -> T) -> Option<T> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if !dir.join("nvngx_dlss.dll").is_file() {
        return None;
    }
    let (data, dll) = (wide(&std::env::temp_dir()), wide(dir));
    Some(f(&Paths { data: data.as_ptr(), dll: dll.as_ptr() }))
}

/// The extensions DLSS needs, or None when it cannot run.
fn extensions(instance: vk::Instance, device: vk::PhysicalDevice) -> Option<Vec<&'static CStr>> {
    with_paths(|p| {
        let (mut count, mut list) = (0, std::ptr::null_mut());
        // SAFETY: the shim fills both; the list is NGX's own static storage.
        unsafe {
            if mc3_ngx_extensions(p, instance, device, &mut count, &mut list) != 1 {
                return None;
            }
            if count == 0 {
                return Some(Vec::new());
            }
            Some(std::slice::from_raw_parts(list, count as usize).iter().map(|e| CStr::from_ptr(e.extension_name.as_ptr())).map(|n| &*Box::leak(n.to_owned().into_boxed_c_str())).collect())
        }
    })?
}

/// A Vulkan instance with what DLSS needs, or None: use an ordinary one.
pub fn instance() -> Option<wgpu::Instance> {
    let mut ok = false;
    let desc = wgpu::InstanceDescriptor::new_without_display_handle();
    // SAFETY: the callback only adds extensions the loader reports.
    let raw = unsafe {
        wgpu::hal::vulkan::Instance::init_with_callback(
            &wgpu::hal::InstanceDescriptor { name: "wgpu", flags: desc.flags, memory_budget_thresholds: desc.memory_budget_thresholds, backend_options: desc.backend_options.clone(), telemetry: None, display: None },
            Some(Box::new(|args| {
                let Some(need) = extensions(vk::Instance::null(), vk::PhysicalDevice::null()) else { return };
                let Ok(has) = args.entry.enumerate_instance_extension_properties(None) else { return };
                if need.iter().all(|n| has.iter().any(|h| h.extension_name_as_c_str() == Ok(*n))) {
                    ok = true;
                    for n in need {
                        if !args.extensions.contains(&n) {
                            args.extensions.push(n);
                        }
                    }
                }
            })),
        )
    };
    let raw = raw.ok()?;
    // SAFETY: the instance was just made and has no other owner.
    ok.then(|| unsafe { wgpu::Instance::from_hal::<Vulkan>(raw) })
}

/// `adapter`'s device with what DLSS needs, or None: request an ordinary one.
pub fn request_device(adapter: &wgpu::Adapter, desc: &wgpu::DeviceDescriptor<'_>) -> Option<(wgpu::Device, wgpu::Queue)> {
    // SAFETY: the raw handles are used while the adapter lives; the callback only adds supported extensions.
    unsafe {
        let raw = adapter.as_hal::<Vulkan>()?;
        let need = extensions(raw.shared_instance().raw_instance().handle(), raw.raw_physical_device())?;
        if !need.iter().all(|n| raw.physical_device_capabilities().supports_extension(n)) {
            return None;
        }
        // wgpu picks its features before the callback, so without this one's.
        let mut address = vk::PhysicalDeviceBufferDeviceAddressFeatures::default().buffer_device_address(true);
        let address = &mut address;
        let open = raw.open_with_callback(
            desc.required_features,
            &desc.required_limits,
            &desc.memory_hints,
            Some(Box::new(move |args| {
                let has = args.extensions.contains(&ash::khr::buffer_device_address::NAME);
                for n in need {
                    if !args.extensions.contains(&n) {
                        args.extensions.push(n);
                    }
                }
                if !has && args.extensions.contains(&ash::khr::buffer_device_address::NAME) {
                    *args.create_info = args.create_info.push_next(address);
                }
            })),
        );
        let open = open.map_err(|e| log::warn!("DLSS: {e}")).ok()?;
        adapter.create_device_from_hal::<Vulkan>(open, desc).map_err(|e| log::warn!("DLSS: {e}")).ok()
    }
}

struct Inner {
    adapter: wgpu::Adapter,
    device: wgpu::Device,
}

/// The initialised SDK.
#[derive(Clone)]
pub struct Sdk(Arc<Inner>);

impl Sdk {
    /// For a device of [`request_device`].
    pub fn new(adapter: &wgpu::Adapter, device: &wgpu::Device) -> Option<Sdk> {
        // SAFETY: the handles belong to the device kept in the result.
        let r = unsafe {
            let raw = device.as_hal::<Vulkan>()?;
            let shared = raw.shared_instance();
            let instance = shared.raw_instance();
            with_paths(|p| {
                mc3_ngx_init(p, instance.handle(), raw.raw_physical_device(), raw.raw_device().handle(), shared.entry().static_fn().get_instance_proc_addr, instance.fp_v1_0().get_device_proc_addr)
            })?
        };
        match check(r, "init") {
            Ok(()) => Some(Sdk(Arc::new(Inner { adapter: adapter.clone(), device: device.clone() }))),
            Err(e) => {
                log::info!("DLSS not available: {e}");
                None
            }
        }
    }

    /// The size `mode` renders at for `output`; None when the mode is off for it.
    pub fn render_size(&self, output: (u32, u32), mode: Mode) -> Option<(u32, u32)> {
        if output.0 < 32 || output.1 < 32 {
            return None;
        }
        if mode == Mode::Dlaa {
            return Some(output);
        }
        let (mut w, mut h) = (0, 0);
        // SAFETY: plain values out.
        let r = unsafe { mc3_ngx_optimal(output.0, output.1, mode.value(), &mut w, &mut h) };
        (r == 1 && 0 < w && 0 < h).then_some((w, h))
    }

    /// The history and buffers for one picture; made again when a size or the mode changes.
    pub fn feature(&self, queue: &wgpu::Queue, render: (u32, u32), output: (u32, u32), mode: Mode) -> Result<Feature, String> {
        let mut handle = std::ptr::null_mut();
        let mut encoder = self.0.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("DLSS create") });
        // SAFETY: the command buffer is open and submitted right after.
        let r = unsafe {
            encoder.as_hal_mut::<Vulkan, _, _>(|e| e.map_or(0, |e| mc3_ngx_create(e.raw_handle(), render.0, render.1, output.0, output.1, mode.value(), PRESET, &mut handle)))
        };
        check(r, "create")?;
        queue.submit([encoder.finish()]);
        Ok(Feature { sdk: self.clone(), handle })
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // SAFETY: every feature holds this, so none is left.
        unsafe {
            if let Some(raw) = self.device.as_hal::<Vulkan>() {
                let _ = raw.raw_device().device_wait_idle();
                mc3_ngx_shutdown(raw.raw_device().handle());
            }
        }
    }
}

/// One picture's DLSS.
pub struct Feature {
    sdk: Sdk,
    handle: *mut c_void,
}

impl Feature {
    /// Submits the upscale of `i`, after what was submitted before.
    pub fn evaluate(&self, queue: &wgpu::Queue, i: &Inputs<'_>) -> Result<(), String> {
        let device = &self.sdk.0.device;
        let views = [(i.color, false), (i.depth, false), (i.motion, false), (i.output, true)];
        let mut before = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("DLSS inputs") });
        before.transition_resources(
            std::iter::empty(),
            views.iter().map(|&(v, write)| wgpu::TextureTransition { texture: v.texture(), selector: None, state: if write { wgpu::TextureUses::STORAGE_READ_WRITE } else { wgpu::TextureUses::RESOURCE } }),
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("DLSS") });
        // SAFETY: the textures are alive and in the states NGX wants, which it restores; both are submitted in order.
        let r = unsafe {
            let raw = self.sdk.0.adapter.as_hal::<Vulkan>().ok_or("not Vulkan")?;
            let mut images = [Image { view: vk::ImageView::null(), image: vk::Image::null(), format: 0, width: 0, height: 0, write: 0 }; 4];
            for (out, &(v, write)) in images.iter_mut().zip(&views) {
                let t = v.texture();
                *out = Image {
                    view: v.as_hal::<Vulkan>().ok_or("not Vulkan")?.raw_handle(),
                    image: t.as_hal::<Vulkan>().ok_or("not Vulkan")?.raw_handle(),
                    format: raw.texture_format_as_raw(t.format()).as_raw(),
                    width: t.width(),
                    height: t.height(),
                    write: write as u32,
                };
            }
            encoder.as_hal_mut::<Vulkan, _, _>(|e| e.map_or(0, |e| mc3_ngx_evaluate(e.raw_handle(), self.handle, images.as_ptr(), i.jitter[0], i.jitter[1], i.reset as i32, i.frame_ms)))
        };
        check(r, "evaluate")?;
        queue.submit([before.finish(), encoder.finish()]);
        Ok(())
    }
}

impl Drop for Feature {
    fn drop(&mut self) {
        // SAFETY: the GPU is idle, so nothing uses the feature any more.
        unsafe {
            if let Some(raw) = self.sdk.0.device.as_hal::<Vulkan>() {
                let _ = raw.raw_device().device_wait_idle();
            }
            if let Err(e) = check(mc3_ngx_release(self.handle), "release") {
                log::warn!("DLSS: {e}");
            }
        }
    }
}

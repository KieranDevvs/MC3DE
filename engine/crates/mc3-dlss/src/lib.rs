//! NVIDIA DLSS super resolution and DLAA for the renderer (PC-only, PC-08), on wgpu's Vulkan backend.
//!
//! Built when `DLSS_SDK` and `VULKAN_SDK` point at the two SDKs (build.rs), else every call reports DLSS as missing.
//! The DLL is loaded at run time from beside the executable; without it, an NVIDIA RTX GPU or the driver, the same.
//! No frame generation and no ray reconstruction are linked, asked for or loaded, and the SDK's online update of its
//! models is never called, so the model is the shipped DLL's.

/// The model used in every mode: preset L, DLSS 4.5's transformer, which the SDK's guide gives as the sharpest and most
/// stable with the least ghosting.
pub const PRESET: u32 = 12;

/// How much DLSS upscales.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// No upscaling: antialiasing at the full size.
    Dlaa,
    Quality,
    Balanced,
    Performance,
    UltraPerformance,
}

impl Mode {
    /// NVSDK_NGX_PerfQuality_Value.
    #[cfg_attr(not(ngx), allow(dead_code))]
    fn value(self) -> i32 {
        match self {
            Mode::Performance => 0,
            Mode::Balanced => 1,
            Mode::Quality => 2,
            Mode::UltraPerformance => 3,
            Mode::Dlaa => 5,
        }
    }
}

/// What one evaluation reads and writes; all but `output` at the render size.
pub struct Inputs<'a> {
    pub color: &'a wgpu::TextureView,
    /// One channel, 0 near .. 1 far.
    pub depth: &'a wgpu::TextureView,
    /// Rg16Float: pixels from here to where the surface was in the last frame, y down, without jitter.
    pub motion: &'a wgpu::TextureView,
    /// A storage texture at the output size.
    pub output: &'a wgpu::TextureView,
    /// How far this frame's picture is moved, in render pixels, y down.
    pub jitter: [f32; 2],
    /// Forget the last frames (a cut).
    pub reset: bool,
    /// Milliseconds since the last frame.
    pub frame_ms: f32,
}

/// The jitter of frame `n`: Halton (2, 3) in −0.5..0.5 over 8 · (output / render)² phases (the SDK guide, 3.7.1).
pub fn jitter(n: u32, render: (u32, u32), output: (u32, u32)) -> [f32; 2] {
    let ratio = output.0 as f32 / render.0.max(1) as f32;
    let phases = ((8.0 * ratio * ratio).ceil() as u32).max(8);
    let halton = |base: u32| {
        let (mut i, mut f, mut r) = (n % phases + 1, 1.0, 0.0);
        while 0 < i {
            f /= base as f32;
            r += f * (i % base) as f32;
            i /= base;
        }
        r - 0.5
    };
    [halton(2), halton(3)]
}

#[cfg(ngx)]
mod ngx;
#[cfg(ngx)]
pub use ngx::{Feature, Sdk, instance, request_device};

#[cfg(not(ngx))]
mod stub {
    use super::{Inputs, Mode};
    use std::convert::Infallible;

    /// The initialised SDK; never made in a build without it.
    #[derive(Clone)]
    pub struct Sdk(Infallible);
    pub struct Feature(Infallible);

    pub fn instance() -> Option<wgpu::Instance> {
        None
    }

    pub fn request_device(_: &wgpu::Adapter, _: &wgpu::DeviceDescriptor<'_>) -> Option<(wgpu::Device, wgpu::Queue)> {
        None
    }

    impl Sdk {
        pub fn new(_: &wgpu::Adapter, _: &wgpu::Device) -> Option<Sdk> {
            None
        }

        pub fn render_size(&self, _: (u32, u32), _: Mode) -> Option<(u32, u32)> {
            match self.0 {}
        }

        pub fn feature(&self, _: &wgpu::Queue, _: (u32, u32), _: (u32, u32), _: Mode) -> Result<Feature, String> {
            match self.0 {}
        }
    }

    impl Feature {
        pub fn evaluate(&self, _: &wgpu::Queue, _: &Inputs<'_>) -> Result<(), String> {
            match self.0 {}
        }
    }
}
#[cfg(not(ngx))]
pub use stub::{Feature, Sdk, instance, request_device};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jitter_covers_the_pixel_evenly() {
        for (render, phases) in [((1920, 1080), 8), ((1280, 720), 18), ((960, 540), 32), ((640, 360), 72)] {
            let all: Vec<_> = (0..phases).map(|n| jitter(n, render, (1920, 1080))).collect();
            assert!(all.iter().flatten().all(|v| (-0.5..=0.5).contains(v)));
            assert_eq!(jitter(phases, render, (1920, 1080)), all[0], "{render:?}");
            assert!((1..all.len()).all(|k| all[k] != all[k - 1]));
            for axis in 0..2 {
                let mean = all.iter().map(|j| j[axis]).sum::<f32>() / phases as f32;
                assert!(mean.abs() < 0.08, "{render:?} {mean}");
            }
        }
    }
}

//! The PS2's two frame buffers (DAT_0061C39D = 1: DAT_00715A38's low bit picks one). The loading thread (FUN_001AAB40)
//! never clears them: FUN_005295E8 sends only the drawing environment and FUN_001AACD8 the movie's shapes. So a loading
//! screen is drawn over the last two pictures, one pass on each in turn; that is how `transition`'s black shapes wipe
//! the picture away.

/// The buffer pass `n` draws into.
pub fn page(n: usize) -> usize {
    n & 1
}

/// The buffer on screen after `n` passes.
pub fn shown(n: usize) -> usize {
    page(n.wrapping_add(1))
}

pub struct Pages {
    textures: [wgpu::Texture; 2],
    /// Pictures so far (DAT_00715A38).
    count: usize,
    /// The buffers are ahead of the window: `show` put them there, so the presented frame is not kept.
    own: bool,
}

impl Pages {
    /// What a frame needs to be copied to and from a buffer.
    pub const USAGE: wgpu::TextureUsages = wgpu::TextureUsages::COPY_SRC.union(wgpu::TextureUsages::COPY_DST);

    fn new(device: &wgpu::Device, like: &wgpu::Texture) -> Pages {
        let make = || {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("frame buffer"),
                size: like.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: like.format(),
                usage: Pages::USAGE | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
        };
        Pages { textures: [make(), make()], count: 0, own: false }
    }

    /// The buffers for frames like `frame`, made black on the first use and at a new size.
    fn fit<'a>(pages: &'a mut Option<Pages>, device: &wgpu::Device, frame: &wgpu::Texture) -> &'a mut Pages {
        if pages.as_ref().is_none_or(|p| p.textures[0].size() != frame.size()) {
            *pages = Some(Pages::new(device, frame));
        }
        pages.as_mut().unwrap()
    }

    /// Keeps a picture about to be shown.
    pub fn keep(pages: &mut Option<Pages>, device: &wgpu::Device, queue: &wgpu::Queue, frame: &wgpu::Texture) {
        if !frame.usage().contains(Pages::USAGE) {
            return;
        }
        let p = Pages::fit(pages, device, frame);
        if std::mem::take(&mut p.own) {
            return;
        }
        copy(device, queue, frame, &p.textures[page(p.count)]);
        p.count = p.count.wrapping_add(1);
    }

    /// The next pass's buffer, uncleared. None when the frames cannot be copied.
    pub fn next(pages: &mut Option<Pages>, device: &wgpu::Device, frame: &wgpu::Texture) -> Option<wgpu::TextureView> {
        if !frame.usage().contains(Pages::USAGE) {
            return None;
        }
        let p = Pages::fit(pages, device, frame);
        let view = p.textures[page(p.count)].create_view(&Default::default());
        p.count = p.count.wrapping_add(1);
        Some(view)
    }

    /// Puts the last pass's buffer into `frame`.
    pub fn show(pages: &mut Option<Pages>, device: &wgpu::Device, queue: &wgpu::Queue, frame: &wgpu::Texture) {
        let p = Pages::fit(pages, device, frame);
        copy(device, queue, &p.textures[shown(p.count)], frame);
        p.own = true;
    }
}

fn copy(device: &wgpu::Device, queue: &wgpu::Queue, from: &wgpu::Texture, to: &wgpu::Texture) {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame buffer copy") });
    encoder.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), from.size());
    queue.submit([encoder.finish()]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_alternate_and_the_last_one_shows() {
        assert_eq!([page(0), page(1), page(2)], [0, 1, 0]);
        for n in 1..5 {
            assert_eq!(shown(n), page(n - 1));
        }
    }
}

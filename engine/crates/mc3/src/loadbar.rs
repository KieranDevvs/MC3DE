//! The loading indicator (port-only: the game sets no progress value, docs/formats/loading.md "Loading indicator").
//! The loading threads report the stage they have reached; the screen draws a bar that eases towards it, with a light
//! sweeping along it so that a long stage still shows movement.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use mc3_render::ui::{Sprite, UiTexture};

/// The load's stages as shares of the whole, by their measured lengths (a city load: the scene file about a third, the
/// world around it a third, the GPU upload a third).
pub const SCENE: f32 = 0.35;
pub const TRAFFIC: f32 = 0.5;
pub const PROPS: f32 = 0.6;
pub const LOADED: f32 = 0.7;
pub const READY: f32 = 1.0;

/// How far a load has come, shared between its thread and the screen (f32 bits).
#[derive(Clone, Default)]
pub struct Progress(Arc<AtomicU32>);

thread_local! {
    static CURRENT: RefCell<Option<Progress>> = const { RefCell::new(None) };
}

impl Progress {
    /// Makes this the progress [`step`] reports to on the calling thread.
    pub fn attach(&self) {
        CURRENT.with(|c| *c.borrow_mut() = Some(self.clone()));
    }

    /// Non-negative f32s order like their bits, so the largest stage reached stays.
    pub fn set(&self, share: f32) {
        self.0.fetch_max(share.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// A stage reached on a loading thread; nothing on any other thread (headless loads).
pub fn step(share: f32) {
    CURRENT.with(|c| {
        if let Some(p) = &*c.borrow() {
            p.set(share);
        }
    });
}

/// The bar on screen.
#[derive(Default)]
pub struct Bar {
    shown: f32,
    clock: f32,
}

impl Bar {
    /// Eases towards the stage reached and, within a stage, creeps a little past it.
    pub fn update(&mut self, dt: f32, reached: f32) {
        self.clock += dt;
        let target = if reached >= READY { READY } else { (reached + 0.08).min(0.97) };
        let rate = if target - self.shown > 0.08 { 6.0 } else { 0.8 };
        self.shown += (target - self.shown).max(0.0) * (1.0 - (-dt * rate).exp());
    }

    /// The bar's rectangle (x, y, w, h) in a `w` × `h` window.
    pub fn rect(w: f32, h: f32) -> [f32; 4] {
        let bw = w * 0.4;
        [(w - bw) * 0.5, h * 0.96, bw, (h / 180.0).round().max(3.0)]
    }

    pub fn sprites(&self, white: UiTexture, w: f32, h: f32) -> Vec<Sprite> {
        let [x, y, bw, bh] = Self::rect(w, h);
        let quad = |x: f32, w: f32, c: [f32; 4]| Sprite::new(white, [x, y, w, bh], [0.0, 0.0, 1.0, 1.0], c);
        let mut out = vec![quad(x, bw, [1.0, 1.0, 1.0, 0.18]), quad(x, bw * self.shown, [0.95, 0.62, 0.1, 1.0])];
        // The light crosses the whole bar every 1.4 s.
        let (lw, p) = (bw * 0.12, (self.clock / 1.4).fract());
        let (a, b) = ((x - lw + (bw + lw) * p).max(x), (x + (bw + lw) * p).min(x + bw));
        if a < b {
            out.push(quad(a, b - a, [1.0, 1.0, 1.0, 0.45]));
        }
        out
    }
}

/// The loading symbol over the intro movie: eight dots in a ring in the lower right corner, the brightest running
/// round once a second.
pub fn spinner(white: UiTexture, clock: f32, w: f32, h: f32) -> Vec<Sprite> {
    let (ring, dot) = (h * 0.026, h * 0.0055);
    let (cx, cy) = (w - h * 0.075, h - h * 0.075);
    let mut out = Vec::new();
    // A dark edge first: the movie may be white behind the symbol.
    for (size, dark) in [(dot * 1.5, true), (dot, false)] {
        for i in 0..8 {
            let a = i as f32 / 8.0 * std::f32::consts::TAU;
            let age = (clock - i as f32 / 8.0).rem_euclid(1.0);
            let alpha = 1.0 - 0.85 * age;
            let (x, y) = (cx + ring * a.sin(), cy - ring * a.cos());
            let color = if dark { [0.0, 0.0, 0.0, alpha * 0.6] } else { [1.0, 1.0, 1.0, alpha] };
            out.push(Sprite::new(white, [x - size, y - size, size * 2.0, size * 2.0], [0.0, 0.0, 1.0, 1.0], color));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_reach_only_the_attached_thread_and_never_go_back() {
        let p = Progress::default();
        step(0.9);
        assert_eq!(p.get(), 0.0);
        let q = p.clone();
        std::thread::spawn(move || {
            q.attach();
            step(PROPS);
            step(SCENE);
        })
        .join()
        .unwrap();
        assert_eq!(p.get(), PROPS);
    }

    #[test]
    fn the_bar_only_moves_forward_and_fills_when_ready() {
        let mut b = Bar::default();
        let mut last = 0.0;
        for i in 0..600 {
            b.update(1.0 / 60.0, if i < 300 { SCENE } else { READY });
            assert!(b.shown >= last && b.shown <= 1.0);
            if i == 299 {
                assert!(b.shown > SCENE && b.shown < SCENE + 0.1);
            }
            last = b.shown;
        }
        assert!(last > 0.99);
    }
}

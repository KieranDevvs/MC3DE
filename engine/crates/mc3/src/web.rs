//! The browser build (PC-09, PC-only): the engine in a web worker, drawing to the page's canvas. `web/engine-worker.js`
//! starts it, runs a frame per animation frame, and hands it the page's keys, mouse and gamepads; the sound goes back
//! to the page. The game itself is the desktop's.

use super::*;
use wasm_bindgen::prelude::*;

/// `log` to the worker's console.
struct Console;

impl log::Log for Console {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= if m.target().starts_with("wgpu") || m.target().starts_with("naga") { log::Level::Warn } else { log::Level::Info }
    }

    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            let line = JsValue::from_str(&format!("[{}] {}", r.target(), r.args()));
            match r.level() {
                log::Level::Error => web_sys::console::error_1(&line),
                log::Level::Warn => web_sys::console::warn_1(&line),
                _ => web_sys::console::log_1(&line),
            }
        }
    }

    fn flush(&self) {}
}

/// Unpacks a file of the disc's ASSETS.DAT (raw DEFLATE) for the page's file layer.
#[wasm_bindgen]
pub fn inflate(stored: &[u8], size: usize) -> Result<Vec<u8>, JsError> {
    miniz_oxide::inflate::decompress_to_vec_with_limit(stored, size).map_err(|e| JsError::new(&e.to_string()))
}

#[wasm_bindgen]
pub struct Engine {
    app: Box<App>,
    /// When the load on screen drew its first frame.
    load_drawn: Option<Instant>,
}

/// Room made before a load's work: a city takes about this much on top of the one being left.
const LOAD_ROOM: usize = 512 << 20;

/// Grows the engine's memory at once by what `bytes` free ones need. The allocator asks the browser for a few pages at a
/// time, each of which costs a large memory milliseconds: 11 s of a garage load's 25 s.
fn reserve(bytes: usize) {
    let mut room = Vec::<u8>::new();
    if room.try_reserve_exact(std::hint::black_box(bytes)).is_err() {
        log::warn!("memory: no {} MB in one piece", bytes >> 20);
    }
    std::hint::black_box(&room);
}

/// How long a loading screen plays before the load's work holds it still: its picture is up by then.
const LOAD_SHOWN: f32 = 1.5;

/// Starts the game on `canvas` with the desktop's command line options.
#[wasm_bindgen]
pub async fn start(canvas: web_sys::OffscreenCanvas, args: Vec<String>) -> Result<Engine, JsError> {
    BOOT.get_or_init(Instant::now);
    if log::set_logger(&Console).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
        std::panic::set_hook(Box::new(|info| log::error!("{info}")));
    }
    open(canvas, args).await.map_err(|e| JsError::new(&format!("{e:#}")))
}

async fn open(canvas: web_sys::OffscreenCanvas, args: Vec<String>) -> Result<Engine> {
    let size = (canvas.width(), canvas.height());
    let args = prepare_args(parse_args_from(args.into_iter())?);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::BROWSER_WEBGPU, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let surface = instance.create_surface(wgpu::SurfaceTarget::OffscreenCanvas(canvas))?;
    let (adapter, device, queue) = gpu(&instance, Some(&surface)).await?;
    let mut app = Box::new(start_app(args)?);
    app.init_surface(None, surface, &adapter, device, queue.clone(), size)?;
    // The browser goes on building the pipelines for some 4 s and shows nothing meanwhile: the first movie, whose clock
    // starts with the first frame, would lose its beginning.
    let built = js_sys::Promise::new(&mut |done, _| {
        queue.on_submitted_work_done(move || {
            let _ = done.call0(&JsValue::NULL);
        })
    });
    let _ = wasm_bindgen_futures::JsFuture::from(built).await;
    Ok(Engine { app, load_drawn: None })
}

impl Engine {
    /// Whether a movie plays or is about to.
    fn movies(&self) -> bool {
        self.app.movie.is_some() || !self.app.movie_queue.is_empty()
    }
}

#[wasm_bindgen]
impl Engine {
    /// One frame, then a load's next piece of work once the frame that shows its screen is out. False: the game ended.
    pub fn frame(&mut self) -> bool {
        self.app.update();
        if self.app.quit {
            return false;
        }
        self.app.draw();
        self.load_drawn = self.app.loading.as_ref().filter(|_| !self.movies()).map(|_| self.load_drawn.unwrap_or_else(Instant::now));
        true
    }

    /// Whether a load's work is to be done now; `work` does it and holds the worker until it is done. It would hold a movie
    /// still, so it comes after them.
    pub fn work_waits(&self) -> bool {
        if self.movies() {
            return false;
        }
        let up = self.app.loading.as_ref().is_none_or(|l| l.quiet) || self.load_drawn.is_some_and(|t| t.elapsed().as_secs_f32() >= LOAD_SHOWN);
        up && mc3_assets::jobs::waiting()
    }

    pub fn work(&mut self) {
        reserve(LOAD_ROOM);
        mc3_assets::jobs::run_one();
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if let Some(g) = &mut self.app.gfx {
            g.resize(width, height);
        }
    }

    /// A key by its W3C code (`KeyboardEvent.code`), with the text it typed.
    pub fn key(&mut self, code: &str, pressed: bool, repeat: bool, text: Option<String>) {
        let code = serde_json::from_value::<KeyCode>(code.into()).ok();
        if self.app.key_input(code, pressed, repeat, text.as_deref()) {
            self.app.quit = true;
        }
    }

    /// The page lost the keyboard: every key is up.
    pub fn release_keys(&mut self) {
        for k in self.app.keys.clone() {
            self.app.key_input(Some(k), false, false, None);
        }
        self.app.input.mouse.buttons = 0;
    }

    /// The mouse at `x`, `y` (0..1 of the canvas) with the game's buttons (left 1, right 2, middle 4).
    pub fn mouse(&mut self, x: f32, y: f32, buttons: u32) {
        let app = &mut self.app;
        if buttons & !app.input.mouse.buttons != 0 && (app.movie.is_some() || app.legal_up()) {
            app.movie_keys.device_press = true;
        }
        app.looking = buttons & 2 != 0;
        (app.input.mouse.x, app.input.mouse.y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        app.input.mouse.buttons = buttons;
    }

    pub fn wheel(&mut self, notches: f32) {
        self.app.wheel = (self.app.wheel + notches).clamp(-4.0, 4.0);
    }

    /// The page's gamepad `n` as the game's button word and stick bytes (lx, ly, rx, ry); no `sticks`: unplugged.
    pub fn pad(&mut self, n: usize, buttons: u32, sticks: &[u8]) {
        let state = <[u8; 4]>::try_from(sticks).ok().map(|sticks| controlmap::PadState { buttons, sticks, ..Default::default() });
        if let Some(p) = self.app.input.page_pads.get_mut(n) {
            *p = state;
        }
    }

    /// The first pad's motors: the small one 0 or 1, the large one 0..255.
    pub fn motors(&self) -> Vec<u8> {
        self.app.input.motors().to_vec()
    }

    /// The next `frames` of the sound, interleaved stereo at `rate` Hz.
    pub fn sound(&self, frames: usize, rate: f32) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        if let Some(s) = &self.app.sound {
            s.render_page(&mut out, rate);
        }
        out
    }
}

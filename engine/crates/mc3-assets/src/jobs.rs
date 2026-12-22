//! Work beside the frames: a thread on the desktop. The browser build (PC-09) has none, so there the jobs wait in a queue
//! and the worker's loop runs one after each frame (`run_one`): what started the job is on screen first.

/// Runs `job` on a thread named `name` with `stack` bytes of stack (None: the default size).
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn(name: &str, stack: Option<usize>, job: impl FnOnce() + Send + 'static) {
    let mut b = std::thread::Builder::new().name(name.into());
    if let Some(n) = stack {
        b = b.stack_size(n);
    }
    b.spawn(job).unwrap_or_else(|e| panic!("spawn the {name} thread: {e}"));
}

#[cfg(target_arch = "wasm32")]
type Job = (String, Box<dyn FnOnce()>);

#[cfg(target_arch = "wasm32")]
thread_local! {
    static QUEUE: std::cell::RefCell<std::collections::VecDeque<Job>> = Default::default();
}

#[cfg(target_arch = "wasm32")]
pub fn spawn(name: &str, _stack: Option<usize>, job: impl FnOnce() + 'static) {
    QUEUE.with_borrow_mut(|q| q.push_back((name.into(), Box::new(job))));
}

/// Whether a job waits.
#[cfg(target_arch = "wasm32")]
pub fn waiting() -> bool {
    QUEUE.with_borrow(|q| !q.is_empty())
}

/// Runs the oldest waiting job.
#[cfg(target_arch = "wasm32")]
pub fn run_one() {
    let job = QUEUE.with_borrow_mut(|q| q.pop_front());
    if let Some((name, job)) = job {
        let start = crate::time::Instant::now();
        job();
        log::info!("{name}: {:.2} s", start.elapsed().as_secs_f32());
    }
}

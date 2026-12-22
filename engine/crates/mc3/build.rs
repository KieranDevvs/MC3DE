//! The main thread's stack. `Game` is about 67 KB (some 250 fields, no large arrays) and moves by value through the
//! load (`load_keeping` → `base` → `load_rest`) and into `App` (about 174 KB); each by-value hop reserves its own
//! copy in the caller's frame. Measured 2026-12-13 on `--replay-check`: main's frame is ~136 KB, `replay_check`'s
//! ~200 KB, `load_keeping`'s ~330 KB, so `Game::base` starts 665 KB deep, against Windows' default 1 MiB reserve.
//! The executable's main thread therefore reserves `STACK` (address space only; pages are committed as used), the
//! same size `GAME_STACK` gives the loader thread (main.rs).

const STACK: u64 = 32 * 1024 * 1024;

fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    match (os.as_str(), env.as_str()) {
        ("windows", "msvc") => println!("cargo:rustc-link-arg-bins=/STACK:{STACK}"),
        ("windows", "gnu") => println!("cargo:rustc-link-arg-bins=-Wl,--stack,{STACK}"),
        // The browser build (PC-09): the worker's only stack.
        ("unknown", _) => println!("cargo:rustc-link-arg-bins=-zstack-size={STACK}"),
        // Linux and macOS take the main thread's stack from the process limit (8 MiB by default).
        _ => {}
    }
    println!("cargo:rerun-if-changed=build.rs");
}

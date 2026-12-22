# Contributing to MC3DE

MC3DE ports *Midnight Club 3: DUB Edition Remix* (PS2, PAL SLES-53717) to PC by reverse engineering the disc's data
and executable and reimplementing them. This guide covers the architecture, the house rules, and how to add a format or an
engine system.

## Ground rules

1. **No game data or game code in the repository.**
   - Disc files, exports, Ghidra projects and decompiled output stay in the git-ignored folders `game/`, `out/`,
     `ghidra/` and `scratch/`.
   - Never commit `*.iso`, extracted assets, PNGs or glTFs made from game data, or pasted decompiler output.
   - Describe behaviour in your own words and code; cite addresses (`FUN_0050CE60`, `DAT_006E0660`) instead of
     copying code.
2. **No guessing.** Every value and behaviour comes from the executable or the data.
   - When you must ship something before it is traced, list it under "Known guesses to replace" in
     `docs/port-checklist.md` with what is interim and what is already known.
   - When it is traced, tick the entry and say how.
3. **The checklist is the plan.** Tick `docs/port-checklist.md` items in the same commit as the work, with a short
   note of what was done and what is still open ("partial: …").
4. **Tests must pass.** Run both suites before committing:
   - `dotnet test -c Release` must print `Passed!` and no `Failed!`.
   - `cargo test --release`, run in `engine/`, must pass.
   - For career changes, optionally run `python tools/career_smoke.py` from the repository root
     with exported assets and a release build. It uses a temporary profile and a hidden, muted
     game to check purchase, race payout, free-roam position, save reload and garage entry.
     `tools/arcade_smoke.py` (an arcade race from the menus) and `tools/autocross_smoke.py` work the same way.

### Building with DLSS (optional)

Set `DLSS_SDK` to a clone of NVIDIA's DLSS SDK (github.com/NVIDIA/DLSS, 310.9.1 used) and `VULKAN_SDK` to the Vulkan SDK
before `cargo build`; it needs a C compiler. Without them the engine builds the same but its DLSS option stays off.
Nothing of the SDK goes in the repository. `mc3 <scene> --shot x.png --dlss quality --dlss-check 48 <dir>` compares the
last frames of a drive with a 16-sample picture of each. With both set, `python tools/release.py` packs DLSS too; the
option still starts off. Such builds are for private use: the game does not show the NVIDIA marks that the SDK's licence
asks of a build passed on.

### The browser build

`rustup target add wasm32-unknown-unknown` once, then `python tools/release_web.py`. The script builds the engine
(`engine/crates/mc3/src/web.rs` is its front door), writes its JavaScript with `web/glue` (wasm-bindgen's library, so no
separate tool is installed) and publishes the disc tool (`src/MC3DE.Web`, which is not in `MC3DE.slnx`: the desktop
builds never need it). How the parts meet is in `docs/engine/browser.md`. Engine code must not touch the disk, clock or
threads directly: use `mc3_assets::fs`, `time` and `jobs`, which are `std` on the desktop.

## Architecture

```
disc (.iso) ──setup──> game/ ──MC3DE.Tool exports──> out/engine/ (glTF, audio, tunes, strings, movies)
                                                          │
                                       engine/ (Rust, wgpu) loads out/engine, out/assets and out/png
```

| Part | Language | Role |
|---|---|---|
| `src/MC3DE.Formats` | C# | Readers for the disc formats (archives, textures, meshes, audio, tunes, movies…). No UI, no engine code. |
| `src/MC3DE.Tool` | C# | The `mc3de` command line: `setup`, `extract`, `gltf`, `world`, `audio`, `movies`, … Converts game data into the engine's asset contract. |
| `src/MC3DE.Viewer` | C# / WPF | Windows viewer for textures and models (a debugging aid). |
| `tests/MC3DE.Formats.Tests` | C# / xUnit | Format tests. |
| `engine/crates/mc3-assets` | Rust | Engine-side readers (glTF scenes, tunes, packed runtime data such as fog packs, props, road graph). |
| `engine/crates/mc3-render` | Rust | wgpu renderer: scene passes reproducing the PS2 GS states, UI / sprite layer, post. |
| `engine/crates/mc3-dlss` | Rust, C | PC-only: the calls into NVIDIA's DLSS SDK; a stub without it. |
| `engine/crates/mc3-audio` | Rust | cpal mixer, PS-ADPCM and WAV decoding, banks. |
| `engine/crates/mc3` | Rust | The game: car simulation (`carsim`), camera, input, sound models, HUD, particles, movies, main loop. |
| `src/MC3DE.Web`, `web/` | C#, JavaScript | PC-only: the browser build's disc tool and page (`docs/engine/browser.md`). |
| `tools/` | PowerShell / Python | Ghidra headless scripts, ISO extraction, VU disassembler. |

Documentation:
- `docs/formats/` describes every decoded format and traced system, with addresses.
- `docs/engine/overview.md` and `symbols.csv` map the executable.
- `engine/README.md` defines the tooling → engine asset contract.

## Reverse-engineering workflow

- Ghidra 12.2 with the Emotion Engine extension. Import once with `tools/ghidra/run-headless.ps1 -Import`, then
  decompile functions with:

  ```
  ./tools/ghidra/decompile.ps1 -Name <out> -Addresses 0x50ce60,0x2a6018    # → ghidra/out/<out>.c
  ```

- `./tools/ghidra/decompile-all.ps1` decompiles every function into `ghidra/out/all` (git-ignored). Then
  `python tools/function_coverage.py` rewrites `docs/function-coverage.md` and fails if a function has neither a citation
  in the source nor a verdict in `docs/engine/functions.csv`. Update its row when you port a gap.
- Virtual address ↔ ELF file offset: `va = 0x1A0000 + offset − 0x80`.
- Packed runtime files (`.pck`) are memory images. Word 0 is the load address of file offset 0x80, so a pointer p
  maps to file offset p − base + 0x80.
- Live checks: PCSX2 (2.x) with `EmuCore` `EnablePINE = true` (slot 28011) running the game exposes EE memory over
  PINE; `python tools/pine.py read32 619B10 2`, `ptr 619B10 14`, `readf`, `dump`, `save` / `load SLOT`. Addresses are
  the exe's virtual addresses (the static constants read back unchanged), so a global or a heap object reached through
  one can be compared with the trace. Record such readings in the docs as observed values, with the game state.
- Check every float constant in the disassembly, not just the decompiler's output. Mark anything that is not proven
  with **(inference)** in the docs.

## Adding a format

1. **Survey.** Find the files (`mc3de list game/ASSETS.DAT --filter …`) and the loader in the executable (string
   references, file extensions).
2. **Document.** Write `docs/formats/<topic>.md`: the layout with offsets, which functions read it, and what is still
   open. Update the extension's row in `docs/formats/inventory.md`.
3. **Read it.** Add a reader under `src/MC3DE.Formats/<Area>/`. Keep it pure: bytes in, objects out, no file-system
   assumptions beyond an optional convenience overload.
4. **Test it.**
   - Add a synthetic test built from bytes you write in the test.
   - Add a test over the real files that returns early when the data is missing:

     ```csharp
     var dir = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets", "…");
     if (!Directory.Exists(dir)) return;
     ```

5. **Export it** if the engine needs it: add a `mc3de` command, or extend `setup`, writing into `out/engine/`.

## Adding an engine system

1. Put engine-independent readers of packed data in `mc3-assets`, and gameplay or simulation in `mc3`.
   Rendering goes in `mc3-render` and mixing in `mc3-audio`.
2. Port the traced logic faithfully: keep the game's order of operations, constants and quirks.
   - Name the source function in a comment (`// FUN_00364A90: …`).
   - Keep PC-only conveniences, such as settings and debug keys, clearly separate and documented as such.
3. Tests go in `#[cfg(test)]` modules. Unit tests use synthetic data. Data tests look under `out/` relative to
   `CARGO_MANIFEST_DIR` and return early when the files are missing, so CI without a disc still passes.
4. Load assets only from the engine data folder (`out/engine`, `--data`, `MC3_DATA`) and `out/assets/tune`. A
   missing optional asset logs a warning and the engine continues.
5. New user options go in `settings.rs` (`settings.json`) with a default that matches the PS2 behaviour.

## Test data rules

- Tests never require the disc. Every test that reads game data skips when it is absent.
- Never check in fixtures cut from game files, even small ones. Build synthetic inputs in the test instead.
- Do not print large amounts of game data in test output.

## Commits

- Commit at milestones with a message that says what was traced or built and which checklist items it touches.
- Tick checklist items in the same commit as the work.
- Keep commits free of game material (see the ground rules).

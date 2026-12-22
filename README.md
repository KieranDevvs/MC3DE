# MC3DE

A hobby project to see how far a native PC port of *Midnight Club 3: DUB Edition Remix* (PS2) can get,
working in phases. See `docs/` for findings per phase, `docs/player-guide.md` for controls and settings, and
`CONTRIBUTING.md` for how the project is put together.

**This repository contains no game data or code.** You need your own disc dump. Place the `.iso` in
the repo root (it is git-ignored), then run the one-step setup. It checks the disc is the PAL release
(SLES-53717, by the SHA-1 of its executable; other regions and builds are rejected with a message), extracts it to
`game/` and exports everything the engine loads to `out/engine/` (cities, collision, audio, tunes, strings, every car):

```
dotnet run --project src/MC3DE.Tool -- setup "<your image>.iso"            # --check-only, --game, --out
```

Then run the engine (it finds `out/engine` by itself; `--data <dir>` or `MC3_DATA` point elsewhere):

```
cd engine
cargo run --release                                   # the retail boot: movies, legal screen, title, save select
cargo run --release -- --no-intro                     # straight to the main menu with the newest save
cargo run --release -- tokyo_dusk_rainy --car vp_350z_04   # an explicit scene: drive (collision found beside the city)
cargo run --release -- atlanta_midnight_clear         # an explicit scene without a car: the fly camera
```

With no arguments the boot movies (rockstar, sdlogo, mc3intro) play when they are exported (below; missing ones are
skipped with a log line), then the legal screen, the title, the save select and the main menu. `--no-intro` skips
the movies and the legal screen: the newest save is loaded as the save select's cross would (the save select opens
only when there is no save yet). A scene, or any developer flag (`--race`, `--shot`, `--simulate`, `--movie`, ...),
starts in that scene as before, with no intro.

For boot movies, story scenes, tutorials and reward clips, install ffmpeg on PATH and add
`--movies` to `setup` (several GB). To fill gaps in an existing installation run
`dotnet run --project src/MC3DE.Tool -- movies game/VIDEO out/engine/movies --engine --resume`.
Omit `--resume` to rebuild every movie.

From a release archive (`python tools/release.py` builds one into `dist/`, see `CHANGELOG.md`): unzip it and run
`play --iso "<your image>.iso"` once (setup into `game/` and `out/engine/` beside it, then the game starts); after
that `play` alone starts the game (the retail boot), with engine options after `--` (`play -- tokyo_dusk_rainy --car vp_350z_04`).
`mc3 --version` and `mc3de --version` print the version.

### In a browser

Play it at <https://kierandevvs.github.io/MC3DE/> with your own `.iso`.

`python tools/release_web.py` packs a web page with the engine and the disc tool, both as WebAssembly, into `dist/`;
`--serve 8080` also opens it to this computer at `http://localhost:8080`. The page holds nothing of the game: it asks for
your `.iso`, which is read where it is and never leaves the computer. The Windows app stays the main version. The page
needs WebGPU (Chrome or Edge), about 1 GB of browser storage, and the `.iso` again on each visit (Chrome and Edge can
remember which file it was). The movies play straight from the `.iso`. `.github/workflows/pages.yml`
puts it on GitHub Pages; any other server must serve it over https, with `.wasm` as `application/wasm`.

A rerun of setup keeps files already extracted. To only extract: `python tools/iso/ps2iso.py extract "<your image>.iso" game`.

`game/`, `out/` and `ghidra/` are git-ignored because they hold material from the disc.

## Tools

Requires the .NET 10 SDK or later.

```
dotnet build
dotnet test                                   # game-data tests skip if game/ is missing

# List or extract any .DAT archive
dotnet run --project src/MC3DE.Tool -- list    game/ASSETS.DAT --filter vehicle/
dotnet run --project src/MC3DE.Tool -- extract game/ASSETS.DAT out/assets

# Convert every texture to PNG (add --all-mips for mip levels)
dotnet run --project src/MC3DE.Tool -- textures game/ASSETS.DAT out/png

# Export every model as OBJ + MTL + PNG textures
dotnet run --project src/MC3DE.Tool -- models game/ASSETS.DAT out/models

# Viewer (Windows): Textures and Models tabs; opens game/ASSETS.DAT automatically
dotnet run --project src/MC3DE.Viewer
dotnet run --project src/MC3DE.Viewer -- --model vehicle/va_cop_t/va_cop_t.type
```

Ghidra (12.2 + [ghidra-emotionengine-reloaded](https://github.com/chaoticgd/ghidra-emotionengine-reloaded)),
with `GHIDRA_INSTALL_DIR` set:

```
./tools/ghidra/run-headless.ps1 -Import                       # once: import + analyse
./tools/ghidra/run-headless.ps1 -Script DecompileRefs.java -ScriptArgs 0x619F88,48
```

## Layout

| Path | Purpose |
|---|---|
| `docs/` | Findings and format notes, one file per phase |
| `docs/port-checklist.md` | **Everything left for the complete PC port**, ticked off as work lands (`tools/port-progress.ps1` summarises) |
| `docs/formats/` | One page per decoded file format |
| `docs/engine/` | Executable map: boot, main loop, resource loading; `symbols.csv` names for Ghidra |
| `src/MC3DE.Formats` | C# library: game file formats (archives, textures, models, PNG/OBJ export) |
| `src/MC3DE.Tool` | `mc3de` command-line tool |
| `src/MC3DE.Viewer` | WPF texture and 3D model viewer |
| `engine/` | The game engine (Rust, wgpu: Vulkan/DX12/Metal/GL); loads glTF exported by the tooling |
| `tools/capture-window.ps1` | Screenshot a running window (used to check the viewer) |
| `tests/` | xUnit tests (synthetic + against your extracted disc) |
| `tools/iso` | Dual-layer PS2 ISO extractor (Python) |
| `tools/ghidra` | Headless Ghidra runner and scripts |
| `game/` | Extracted disc (ignored) |
| `out/` | Anything exported from game data (ignored) |
| `ghidra/` | Ghidra project for the executable (ignored) |

## Progress

| Area | Status | Notes |
|---|---|---|
| Disc (dual-layer ISO) | Done | `docs/phase1-disc-survey.md` |
| Archives (ASSETS/TEXTURE/BANKS/STREAMS) | Done | names, compression, duplicates; STREAMS names are hashes |
| `.tex` textures | Done | all 1,718 decode; viewer + PNG export |
| Text models (`.type/.mesh/.skel`) | Done | 65 models (fx, traffic cars); OBJ export |
| Car part meshes (`*.mesh.pck`) | Done | 4,135 parts; strip ADC flag from VU1 microcode |
| Car body meshes (embedded in `vp_*.pck`) | Done | found by scanning; body renders |
| Car assembly (`vp_x.dat:car`) | Done | body, glass, stock parts; tyre/rim model and size per axle from the stock `.carcfg`; paint is preview colours (runtime) |
| Car definition (`vp_*.pck`) details | Partial | LODs, shaders, wheel positions; skeleton (suspension parts) next |
| Vehicle packs (`resources/vehicle/*.ppf`) | Done | textures (PSMT8/PSMT4, GS TEX0) and slot meshes (tyres) |
| City geometry (`resources/city/*.pck`) | Done | 1,353 meshes, 651 placed instances (Atlanta); strip flags from normals or U bit 0, no slivers |
| City textures and shaders | Done | 3,061 decode; shaders parsed per tag; detail layers baked; window layers approximated (needs a two-UV renderer) |
| Audio: STREAMS.DAT | Done | 2,213 RSTM streams to WAV, mono + stereo |
| Audio: BANKS.DAT | Done | 3,361 sounds from SBlk tone tables, per-sound sample rates |
| VU1 microcode | Tooling done | `tools/vu/vudis.py`; 22 programs, mesh renderers identified |
| Engine runtime (`engine/`) | Started | Rust + wgpu; renders Atlanta with exact city window/detail layers; fly camera |
| Engine map | First pass | boot, main loop states, level load, in-place resource fixup, shader class IDs, `shaderlib` templates (`docs/engine/overview.md`) |

## Phases

1. **Disc survey** — done, see `docs/phase1-disc-survey.md`
2. Map the code (Ghidra + PS2 plugin) — tooling in place (`tools/ghidra`, `tools/vu`)
3. Choose a port strategy (static recompilation vs decompilation)
4. Boot natively
5. Graphics
6. Controls, audio, streaming
7. Polish

## Legal

The project's original code is available under the [MIT License](LICENSE).
This grant excludes game code and assets, trademarks and third-party components.
See [third-party notices](THIRD_PARTY_NOTICES.md) for dependency licenses.

- This repository, and any build or release made from it, contains **no Rockstar Games code or assets**: no
  executable code, decompiled code, textures, models, audio, video, text or other data from the game. Everything
  the engine shows or plays is extracted at setup time from the user's own disc, into git-ignored folders
  (`game/`, `out/`), and never redistributed.
- The project's tooling reads the game's file formats and the engine reimplements its behaviour from
  documented findings (`docs/`); the reverse-engineering notes describe behaviour and data layouts and do not
  reproduce the original code.
- MC3DE is an unofficial fan project, not affiliated with or endorsed by Rockstar Games or Take-Two Interactive.
  *Midnight Club* and *Rockstar Games* are trademarks of their respective owners.

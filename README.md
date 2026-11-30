# MC3DE

A hobby project to see how far a native PC port of *Midnight Club 3: DUB Edition Remix* (PS2) can get,
working in phases. See `docs/` for findings per phase.

**This repository contains no game data or code.** You need your own disc dump. Place the `.iso` in
the repo root (it is git-ignored), then extract it:

```
python tools/iso/ps2iso.py extract "<your image>.iso" game
```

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
| `docs/formats/` | One page per decoded file format |
| `src/MC3DE.Formats` | C# library: game file formats (archives, textures, models, PNG/OBJ export) |
| `src/MC3DE.Tool` | `mc3de` command-line tool |
| `src/MC3DE.Viewer` | WPF texture and 3D model viewer |
| `tools/capture-window.ps1` | Screenshot a running window (used to check the viewer) |
| `tests/` | xUnit tests (synthetic + against your extracted disc) |
| `tools/iso` | Dual-layer PS2 ISO extractor (Python) |
| `tools/ghidra` | Headless Ghidra runner and scripts |
| `game/` | Extracted disc (ignored) |
| `out/` | Anything exported from game data (ignored) |
| `ghidra/` | Ghidra project for the executable (ignored) |

## Phases

1. **Disc survey** — done, see `docs/phase1-disc-survey.md`
2. Map the code (Ghidra + PS2 plugin)
3. Choose a port strategy (static recompilation vs decompilation)
4. Boot natively
5. Graphics
6. Controls, audio, streaming
7. Polish

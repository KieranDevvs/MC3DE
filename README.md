# MC3DE

A hobby project to see how far a native PC port of *Midnight Club 3: DUB Edition Remix* (PS2) can get,
working in phases. See `docs/` for findings per phase.

**This repository contains no game data or code.** You need your own disc dump. Place the `.iso` in
the repo root (it is git-ignored), then extract it:

```
python tools/iso/ps2iso.py extract "<your image>.iso" game
```

`game/`, `out/` and `ghidra/` are git-ignored because they hold material from the disc.

## Layout

| Path | Purpose |
|---|---|
| `docs/` | Findings and format notes, one file per phase |
| `tools/` | Our tools (disc extraction, archive readers, viewers) |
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

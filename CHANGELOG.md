# Changelog

Versions follow [Semantic Versioning](https://semver.org/); the engine (`engine/crates/mc3/Cargo.toml`) and the
setup tool (`src/MC3DE.Tool/MC3DE.Tool.csproj`) share one version, and `python tools/release.py` packs a build for
it. A release needs its section here. Progress is tracked item by item in `docs/port-checklist.md`.

## [Unreleased]

- Start modes: with no arguments the engine boots as the retail game (the boot movies when exported, the legal
  screen, the title, the save select, the main menu); `--no-intro` goes straight to the main menu with the newest
  save; a scene (or a developer flag) drops into that city as before. The old no-argument fly view is
  `mc3 atlanta_midnight_clear`; `--intro` is now a hidden no-op.
- One key, mouse click or pad press skips both studio logos at boot (the PS2 game does not allow it).
- The title follows the intro movie at once, without the black screen and stray music in between. The intro shows a
  loading symbol until it can be skipped, and a city's upload no longer freezes the picture.
- Fixed: with the studio logos left to play out, the intro movie was black and the window froze.
- Each profile keeps its own game options (controls, camera, HUD, volumes, subtitles, language); a new profile starts
  from the game's defaults in the language in use.
- Gamepad vibration from the game's own effects (skids, bumps, surfaces, impacts, wrecks, boosts); setting
  `vibration`.

## [0.1.0] - unreleased

First packaged build: a work-in-progress port, not a complete game.

- Setup: `mc3de setup <iso>` / `mc3de play --iso <iso>` checks the PAL disc (SLES-53717), extracts it and exports
  every city, car, sound, tune and string the engine loads. No game data ships with the release.
- Engine: the four cities in every time of day and weather, free roam and races in them with the player's car,
  opponents, traffic, cops and trains; the PS2 car physics, abilities, damage, HUD, pause menu, music and sound.
- PC: settings file (resolution, window mode, MSAA, render scale, FXAA, PS2 look, draw distance, LOD bias),
  keyboard, mouse and gamepad maps, mod folders, frustum culling.

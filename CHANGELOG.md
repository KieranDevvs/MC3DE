# Changelog

Versions follow [Semantic Versioning](https://semver.org/); the engine (`engine/crates/mc3/Cargo.toml`) and the
setup tool (`src/MC3DE.Tool/MC3DE.Tool.csproj`) share one version, and `python tools/release.py` packs a build for
it. A release needs its section here. Progress is tracked item by item in `docs/port-checklist.md`.

## [Unreleased]

- The game also runs in a web page, as another way in beside the Windows app: choose your own disc image and it plays from
  it (`python tools/release_web.py`). The movies play from the disc image too, without ffmpeg.
- `mc3de setup` now exports everything the engine reads. Loading screens, garage screens, shader templates, animations,
  cutscenes, occluders and effect textures were missing from a new installation. Run setup again to add them.
- `--backend dx12` no longer stops at the start.
- New picture options under PC Options: texture filtering, ambient occlusion, road reflections, bloom and sharpening, and
  MSAA at 2x and 8x. All are off by default, as is everything the PS2 game does not do. The textures' 16x filtering,
  which was always on, is now off until chosen.
- DLSS and DLAA under PC Options, off by default, on NVIDIA RTX cards in builds made with NVIDIA's SDK. There is no frame
  generation.
- Every PC option takes effect as soon as it is changed, without restarting the game.
- `Keyboard Mappings`, under Options beside `Controller Mappings`, sets the key of every driving and menu action.
- With the keyboard in use, button prompts show the bound key as a picture of a keyboard key; with a pad, the pad's
  buttons as before.
- Leaving a race for the menus, starting a race and playing a movie wipe the last picture to black as on the PS2,
  instead of cutting to black.
- The career's Rewards page shows the view the PS2 code leaves behind it after a race with a starter: the city's origin.
- A tournament's standings replace its race results on the open screen instead of closing and reopening it.
- Quit Game closes the game at once. It could stay open until the mouse moved.
- The camera behind the menus moves as on the PS2: its flights last as long, every options screen has its own view, and
  Quit Game flies back to the title. The city's traffic can be heard behind the menus.
- Changing a volume option, or loading a save with its own volumes, takes effect at once.
- With the music off, the city's ambience plays in the menus too, and its streams follow each other without a gap.
- The music on loading screens repeats until the load is done, and cruises have their own loading screens.
- Falling rain and snow no longer fade into the fog, and each split-screen view has its own weather.
- Headlights in the rear-view mirror no longer vanish when they reach its edge.
- Traffic shadows, neon, rain splashes and marker discs lie on the road, not on cars or loose props in the way.
- Cars reflect the buildings around them. This needs the cities exported again (`mc3de world`, or a new setup).
- Street props dissolve at the end of their draw distance instead of vanishing, and solid props no longer glow.
- The speed blur leaves traffic and trains that move along with you sharp, and the camera's flights between the menu
  screens are blurred, both as on the PS2.
- Traffic cars slide against other cars with the PS2 game's friction, which depends on the cars in the race.
- Parts knocked off traffic cars are lit like their car, and can be hit again after they come to rest.
- Start modes: with no arguments the engine boots as the retail game (the boot movies when exported, the legal
  screen, the title, the save select, the main menu); `--no-intro` goes straight to the main menu with the newest
  save; a scene (or a developer flag) drops into that city as before. The old no-argument fly view is
  `mc3 atlanta_midnight_clear`; `--intro` is now a hidden no-op.
- One key, mouse click or pad press skips both studio logos at boot (the PS2 game does not allow it).
- The boot matches the PS2: the intro, the legal screen, then the camera flight through San Diego to the title. The
  title and the menus are shown on buildings in the city, with traffic and pedestrians behind them. The intro shows a
  loading symbol until it can be skipped, the legal screen can be skipped too, and a city's upload no longer freezes
  the picture.
- City lighting: buildings use the light baked for each placement (lit and dark windows, shaded walls), neon roof
  edges are back, and the night sky is no longer too bright. Run setup again to export the cities with it.
- The logo moves out of the way of the profile list, as on the PS2.
- Restarting a race with the same car no longer goes through a loading screen, as on the PS2; nor does the replay.
- The speed blur and the Disruptor's overlay stay on screen behind the pause menu, and in the replay's on-board shots.
- The career in Tokyo plays its own tutorial movies instead of the other cities'.
- Sound: the tunnel echo is filtered as on the PS2's sound chip, and when every voice is busy the least important,
  oldest sound gives way. Run setup again to export the sound banks (older exports no longer load).
- The cameras collide with what the PS2's do (buildings, large props and traffic, not small props or other cars), lift over
  obstacles behind the car, and changing view mid-transition waits for it to finish.
- The "Press Select" prompt slides in when a career race or tournament is announced, as on the PS2. Run setup again
  to export its picture with a transparent edge.
- The race carries on behind the results, rewards and race-over screens, as on the PS2: rivals' times join the list as
  they finish, and the finish camera moves.
- Fixed: the rewards screen no longer hangs after a race that unlocks car parts. Triangle closes the pause menu, and
  start no longer pauses before the countdown or closes an options screen, as on the PS2.
- Fixed: some pavements and plazas wrecked the car as if it had driven into the sea, and the sea did not. Cobbles and
  alleys also have their own grip and sound again. Run setup again to export the cities with it.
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

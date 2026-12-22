# The browser build (PC-09, PC-only)

Another way to run the engine; the Windows app is the main one, and the PS2 has nothing like it. `tools/release_web.py`
packs it. Nothing from the disc is in the pack.

## Parts

| Where | What |
|---|---|
| `web/main.js`, `index.html` | The page: takes the disc image, passes on keys, mouse, gamepads and size. |
| `web/extract-worker.js` | Once: `mc3de setup --on-demand`. |
| `web/engine-worker.js` | The engine and the disc tool in one worker, drawing to the canvas with WebGPU. |
| `web/disc-tool.js`, `mount.js` | The .NET tool as WebAssembly, seeing the image as `/game` and its output as `/data`. |
| `web/files.js`, `maker.js`, `pack.js` | The files the engine sees (`mc3_assets::fs`). |
| `web/sound.js` | The speakers: an audio worklet fed by the engine's mixer. |

## Where a file comes from

The engine reads files at once, as on the desktop, so everything it may ask for is reachable from its worker without
waiting. The image itself is not copied.

| Files | Source |
|---|---|
| `assets/**` | ASSETS.DAT in the image, by `assets.txt` (name, offset, size, stored size); raw DEFLATE unpacked on opening, the last 64 MB kept in memory |
| `engine/audio/streams/**` | STREAMS.DAT in the image, by `streams.txt` (name, offset, size), never copied |
| `engine/movies/**.pss` | `VIDEO/` in the image, never copied; the engine decodes them (formats/movies.md "Playing a PSS as it is") |
| cities, cars, traffic, trains, race props | made by the tool when first opened (`on-demand.txt`: name, then the command), kept in a 600 MB pack whose oldest files give way |
| the rest of `engine/`, `png/` | made once by the set-up, 192 MB |
| `user/` | saves and settings, in a pack of their own that `Remove game files` leaves alone |

The packs are single files in the origin's private file system, because a synchronous read needs a handle opened
beforehand. A new build of the tool makes the set-up run again.

## Differences from the desktop

- A load blocks the worker (`jobs`): its loading screen plays for 1.5 s, then stands still until the load is done. The sound
  for that time is mixed beforehand.
- The movies are decoded from the disc's own MPEG-2, where the desktop plays what ffmpeg made of them. A load would hold
  a movie still, so it waits until none plays: the boot load comes after the intro, not under it, and the intro can be
  skipped at once.
- The game starts some 4 s after Play, when the browser has built the pipelines (`web::open`): it shows no frame before
  that, and the first movie lost its beginning.
- No DLSS, mods or control port.
- The engine's memory is grown in large steps (`web::reserve`): in the allocator's own small ones a garage load took
  25 s, 11 of them for growing.

## Measured (2026-12-22, Edge 159, RTX 4080 SUPER, 1256 x 628)

Set-up 82 s. San Diego 18 s the first time, 5 s after; Tokyo 12 s the first time, from the menus. Title 180 fps, garage
177, first career race 34 to 160. Engine memory 2.0 GB, steady over five loads and two cities.
The movies: 180 fps, 99 % of the frames within 4.3 ms of work. The sound recorded on its way to the speakers is Story/Sgameint's own
(correlation 1.0) and begins within 4 ms of the first picture.

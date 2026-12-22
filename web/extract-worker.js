// The one-time set-up (PC-09): `mc3de setup --on-demand` on the user's disc image, which keeps the small files everything
// shares. The cities, cars, traffic and props are made from the image while the game runs (`maker.js`).

import { openDisc } from "./disc-tool.js";
import { closePack, openPack } from "./storage.js";

onmessage = async ({ data: { image } }) => {
  try {
    const disc = await openDisc(image, (line) => postMessage({ line }));
    postMessage({ checked: true });
    const pack = await openPack("shared", true);
    disc.mount(pack, "/data");
    const ok = disc.run(["setup", "/image/disc.iso", "--game", "/game", "--out", "/data/engine", "--on-demand"]);
    closePack(pack);
    if (!ok) throw new Error(disc.problems[0] ?? "The set-up did not finish.");
    postMessage({ done: true });
  } catch (e) {
    postMessage({ error: String(e?.message ?? e) });
  }
};

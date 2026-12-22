// The engine's worker (PC-09): a frame per animation frame on the page's canvas, the page's input in, the sound out.

import init, { inflate, start } from "./engine/mc3.js";
import { openDisc } from "./disc-tool.js";
import { Files } from "./files.js";
import { Assets, Maker, movies, streams } from "./maker.js";
import { openPack } from "./storage.js";

/** The most storage the made files take: some eight cities, or the cars of a long session. */
const CACHE = 600e6;

/** Seconds of sound kept ahead of the speakers. */
const AHEAD = 0.08;

let engine = null;
let sound = null; // { port, rate, sent, played }
let motors = "0,0";
let workTime = 3;
let memory = null;
const early = [];

const handlers = {
  resize: ({ width, height }) => engine.resize(width, height),
  key: ({ code, pressed, repeat, text }) => engine.key(code, pressed, repeat, text),
  release: () => engine.release_keys(),
  mouse: ({ x, y, buttons }) => engine.mouse(x, y, buttons),
  wheel: ({ notches }) => engine.wheel(notches),
  pad: ({ index, buttons, sticks }) => engine.pad(index, buttons, new Uint8Array(sticks)),
};

function fail(e) {
  engine = null;
  postMessage({ failed: String(e?.message ?? e) });
  throw e;
}

function mix(ahead) {
  if (!sound) return;
  const frames = Math.ceil(ahead * sound.rate) - (sound.sent - sound.played);
  if (frames <= 0) return;
  const samples = engine.sound(frames, sound.rate);
  sound.sent += frames;
  sound.port.postMessage(samples, [samples.buffer]);
}

function frame() {
  if (!engine) return;
  try {
    if (!engine.frame()) {
      engine = null;
      postMessage({ ended: true });
      return;
    }
    const now = String(engine.motors());
    if (now !== motors) {
      motors = now;
      postMessage({ motors: now.split(",").map(Number) });
    }
    if (engine.work_waits()) {
      // The load holds this worker, so its sound is mixed first; the frame before it is on screen by the next one.
      mix(workTime);
      requestAnimationFrame(() => {
        const begun = performance.now();
        try {
          engine.work();
        } catch (e) {
          fail(e);
        }
        console.log(`load work: engine memory ${(memory.buffer.byteLength / 1e6).toFixed(0)} MB`);
        workTime = Math.min(20, Math.max(AHEAD, (performance.now() - begun) / 1000));
        requestAnimationFrame(frame);
      });
      return;
    }
    mix(AHEAD);
  } catch (e) {
    fail(e);
  }
  requestAnimationFrame(frame);
}

onmessage = async ({ data }) => {
  if (data.type !== "start") {
    if (engine) handlers[data.type](data);
    else early.push(data);
    return;
  }
  try {
    if (data.sound) {
      sound = { port: data.sound.port, rate: data.sound.rate, sent: 0, played: 0 };
      sound.port.onmessage = ({ data: played }) => (sound.played = played);
    }
    const [disc, wasm] = await Promise.all([openDisc(data.image), init({ module_or_path: new URL("engine/mc3_bg.wasm", import.meta.url) })]);
    memory = wasm.memory;
    const shared = await openPack("shared");
    const maker = new Maker(disc, shared, await openPack("made", false, CACHE));
    globalThis.mc3files = new Files([new Assets(disc, shared, inflate), streams(disc, shared), movies(disc), maker, shared], await openPack("user"));
    engine = await start(data.canvas, data.args);
    for (const e of early) handlers[e.type](e);
    postMessage({ started: true });
    requestAnimationFrame(frame);
  } catch (e) {
    fail(e);
  }
};

// The page of the browser build (PC-09): the user's disc image in, its files kept in the browser's storage, the engine on
// the canvas. The desktop's command line options work in the address: `?args=--overlay --no-intro`.

import { keepImage, keptImage, readSetup, removeGameFiles, writeSetup } from "./storage.js";

const $ = (id) => document.getElementById(id);

/** The disc image this page may read now, and the handle it can ask for again on a later visit. */
let image = null;
let handle = null;
let ready = false;

function show(section) {
  for (const id of ["choose", "working", "ready"]) $(id).hidden = id !== section;
}

function problem(text) {
  $("problem").textContent = text ?? "";
  $("problem").hidden = !text;
}

async function missing() {
  if (!isSecureContext) return "This page needs a secure address (https, or localhost).";
  if (!navigator.gpu || !(await navigator.gpu.requestAdapter().catch(() => null))) return "This browser has no WebGPU, which the engine draws with. A current Chrome or Edge has it.";
  if (!navigator.storage?.getDirectory) return "This browser cannot keep the game files (it has no private file storage).";
  return null;
}

/** The one-time set-up in its worker. */
function extract(onStep) {
  return new Promise((resolve, reject) => {
    const worker = new Worker("extract-worker.js", { type: "module" });
    const end = (f, v) => (worker.terminate(), f(v));
    worker.onmessage = ({ data }) => {
      if (data.done) end(resolve);
      else if (data.error) end(reject, new Error(data.error));
      else onStep(data);
    };
    worker.onerror = (e) => end(reject, new Error(e.message || "The disc tool did not start."));
    worker.postMessage({ image });
  });
}

async function chosen(file, itsHandle, build) {
  problem();
  [image, handle] = [file, itsHandle];
  if (!ready) {
    show("working");
    $("bar").removeAttribute("value");
    $("step").textContent = "Checking the disc image";
    try {
      await removeGameFiles();
      await navigator.storage.persist?.();
      let steps = 0;
      await extract(({ checked }) => {
        if (checked) $("step").textContent = "Taking the menus, sounds and tuning";
        else if ($("step").textContent !== "Checking the disc image") $("bar").value = Math.min(0.98, ++steps / build.steps);
      });
      await writeSetup({ tool: build.tool });
      ready = true;
    } catch (e) {
      console.error(e);
      image = null;
      problem(e.message);
      show("choose");
      return;
    }
  }
  if (handle) await keepImage(handle);
  show("ready");
  $("play").focus();
}

// The game's pad word (docs/formats/controls.md) for the standard gamepad's buttons in their order.
const PAD_BITS = [0x40, 0x20, 0x80, 0x10, 4, 8, 1, 2, 0x100, 0x800, 0x200, 0x400, 0x1000, 0x4000, 0x8000, 0x2000];

async function play() {
  const holder = $("game");
  const canvas = document.createElement("canvas");
  canvas.tabIndex = 0;
  const starting = document.createElement("p");
  starting.textContent = "Starting the game";
  holder.replaceChildren(canvas, starting);
  $("start").hidden = true;
  holder.hidden = false;
  const pixels = () => ({ width: Math.max(1, Math.round(canvas.clientWidth * devicePixelRatio)), height: Math.max(1, Math.round(canvas.clientHeight * devicePixelRatio)) });
  Object.assign(canvas, pixels());

  const worker = new Worker("engine-worker.js", { type: "module" });
  const send = (type, more, transfer) => worker.postMessage({ type, ...more }, transfer);
  const context = new AudioContext({ latencyHint: "interactive" });
  let port = null;
  try {
    await context.audioWorklet.addModule("sound.js");
    const pipe = new MessageChannel();
    const speaker = new AudioWorkletNode(context, "mc3-sound", { numberOfInputs: 0, outputChannelCount: [2] });
    speaker.port.postMessage({ engine: pipe.port1 }, [pipe.port1]);
    speaker.connect(context.destination);
    port = pipe.port2;
  } catch (e) {
    console.warn(`no sound: ${e}`);
  }
  await context.resume();
  const extra = (new URLSearchParams(location.search).get("args") ?? "").split(" ").filter(Boolean);
  const offscreen = canvas.transferControlToOffscreen();
  send("start", { canvas: offscreen, image, args: ["--data", "engine", ...extra], sound: port && { port, rate: context.sampleRate } }, port ? [offscreen, port] : [offscreen]);

  const stop = new AbortController();
  const on = (target, type, f, options) => target.addEventListener(type, f, { signal: stop.signal, ...options });
  const key = (e) => {
    // The browser's own shortcuts stay the browser's.
    if (e.metaKey || (e.ctrlKey && e.key.length === 1) || ["F5", "F11", "F12"].includes(e.code)) return;
    e.preventDefault();
    const pressed = e.type === "keydown";
    send("key", { code: e.code, pressed, repeat: e.repeat, text: pressed && e.key.length === 1 ? e.key : undefined });
  };
  on(window, "keydown", key);
  on(window, "keyup", key);
  on(window, "blur", () => send("release"));
  let buttons = 0;
  const mouse = (e) => {
    buttons = e.buttons & 7;
    const box = canvas.getBoundingClientRect();
    send("mouse", { x: (e.clientX - box.left) / box.width, y: (e.clientY - box.top) / box.height, buttons });
  };
  for (const type of ["pointermove", "pointerdown", "pointerup"]) on(canvas, type, mouse);
  on(canvas, "pointerdown", () => canvas.focus());
  on(canvas, "contextmenu", (e) => e.preventDefault());
  on(canvas, "wheel", (e) => (e.preventDefault(), send("wheel", { notches: -e.deltaY / (e.deltaMode === 1 ? 3 : 100) })), { passive: false });
  const sizes = new ResizeObserver(() => send("resize", pixels()));
  sizes.observe(canvas);

  const last = ["", "", "", ""];
  const pads = () => {
    if (stop.signal.aborted) return;
    const found = navigator.getGamepads();
    for (let i = 0; i < 4; i++) {
      const p = found[i];
      const word = p ? PAD_BITS.reduce((w, bit, b) => (p.buttons[b]?.pressed ? w | bit : w), 0) : 0;
      const sticks = p ? [0, 1, 2, 3].map((a) => Math.min(255, Math.max(0, Math.round(((p.axes[a] ?? 0) + 1) * 127.5)))) : [];
      const now = `${word},${sticks}`;
      if (now === last[i] || (!p && last[i] === "")) continue;
      last[i] = p ? now : "";
      send("pad", { index: i, buttons: word, sticks });
    }
    requestAnimationFrame(pads);
  };
  pads();

  let hum = null;
  const motors = ([small, large]) => {
    clearInterval(hum);
    const pad = [...navigator.getGamepads()].find((p) => p?.vibrationActuator);
    if (!pad) return;
    if (!small && !large) return void pad.vibrationActuator.reset?.();
    const drive = () => pad.vibrationActuator.playEffect("dual-rumble", { duration: 1000, weakMagnitude: Math.min(1, small), strongMagnitude: large / 255 }).catch(() => {});
    drive();
    hum = setInterval(drive, 900);
  };

  const end = (text) => {
    stop.abort();
    sizes.disconnect();
    motors([0, 0]);
    worker.terminate();
    context.close();
    holder.hidden = true;
    holder.replaceChildren();
    $("start").hidden = false;
    problem(text);
    $("play").focus();
  };
  worker.onmessage = ({ data }) => {
    if (data.started) starting.remove();
    else if (data.motors) motors(data.motors);
    else if (data.failed) end(`The game stopped: ${data.failed}`);
    else if (data.ended) end();
  };
  worker.onerror = (e) => end(`The game stopped: ${e.message || "its worker did not start"}`);
  canvas.focus();
}

const build = await (await fetch("build.json", { cache: "no-cache" })).json();
const cannot = await missing();
if (cannot) problem(cannot);
else {
  const setup = await readSetup();
  ready = setup?.tool === build.tool;
  $("first").hidden = ready;
  $("again").hidden = !ready;
  handle = ready ? await keptImage() : null;
  show(handle ? "ready" : "choose");
}

$("drop").onclick = async (e) => {
  // Where the browser has its own picker the page can keep the choice; elsewhere the file input opens.
  if (!window.showOpenFilePicker || e.target === $("image")) return;
  e.preventDefault();
  const [h] = await showOpenFilePicker({ id: "mc3de", types: [{ description: "Disc image", accept: { "application/octet-stream": [".iso"] } }] }).catch(() => []);
  if (h) chosen(await h.getFile(), h, build);
};
$("image").onchange = (e) => e.target.files[0] && chosen(e.target.files[0], null, build);
$("drop").ondragover = (e) => (e.preventDefault(), $("drop").classList.add("over"));
$("drop").ondragleave = () => $("drop").classList.remove("over");
$("drop").ondrop = async (e) => {
  e.preventDefault();
  $("drop").classList.remove("over");
  const file = e.dataTransfer.files[0];
  const item = e.dataTransfer.items[0]?.getAsFileSystemHandle?.();
  if (file) chosen(file, (await item) ?? null, build);
};

$("play").onclick = async () => {
  problem();
  if (!image) {
    try {
      if ((await handle.requestPermission({ mode: "read" })) !== "granted") throw new Error("The page may not read the disc image.");
      image = await handle.getFile();
    } catch (e) {
      problem(`The disc image could not be opened again: ${e.message} Choose it once more.`);
      show("choose");
      return;
    }
  }
  play();
};
$("other").onclick = () => show("choose");
$("remove").onclick = async () => {
  if (!confirm("Remove the game files this page keeps? Your saves and settings stay.")) return;
  await removeGameFiles();
  ready = false;
  $("first").hidden = false;
  $("again").hidden = true;
  show("choose");
};

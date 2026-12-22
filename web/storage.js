// The browser's private storage (OPFS) for the browser build (PC-09): the folder `mc3de` with the shared files' pack, the
// pack of the files last made, the user's own pack (saves and settings), and `setup.json` once the set-up is done.

import { Pack, Ring } from "./pack.js";

export const folder = async () => (await navigator.storage.getDirectory()).getDirectoryHandle("mc3de", { create: true });

/** Opens a pack in a worker; `fresh` empties it first, and `limit` makes it a ring of that many bytes. */
export async function openPack(name, fresh = false, limit = 0) {
  const dir = await folder();
  const open = async (file) => {
    const h = await (await dir.getFileHandle(file, { create: true })).createSyncAccessHandle();
    if (fresh) h.truncate(0);
    return h;
  };
  const [data, index] = [await open(`${name}.pack`), await open(`${name}.json`)];
  return limit ? new Ring(data, index, limit) : new Pack(data, index);
}

export function closePack(pack) {
  pack.commit();
  pack.data.close();
  pack.index.close();
}

/** { tool: the build whose files these are }, null before the set-up */
export async function readSetup() {
  try {
    const file = await (await (await folder()).getFileHandle("setup.json")).getFile();
    return JSON.parse(await file.text());
  } catch {
    return null;
  }
}

export async function writeSetup(setup) {
  const out = await (await (await folder()).getFileHandle("setup.json", { create: true })).createWritable();
  await out.write(JSON.stringify(setup));
  await out.close();
}

/** Removes the game's files; the saves and settings (the user's pack) stay. */
export async function removeGameFiles() {
  const dir = await folder();
  const names = [];
  for await (const name of dir.keys()) if (!name.startsWith("user.")) names.push(name);
  for (const name of names) await dir.removeEntry(name);
}

// The disc image's handle, where the browser can keep one (IndexedDB takes it; OPFS does not).
const base = () =>
  new Promise((resolve, reject) => {
    const r = indexedDB.open("mc3de", 1);
    r.onupgradeneeded = () => r.result.createObjectStore("handles");
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });

async function handles(mode, f) {
  const db = await base();
  try {
    return await new Promise((resolve, reject) => {
      const r = f(db.transaction("handles", mode).objectStore("handles"));
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error);
    });
  } finally {
    db.close();
  }
}

export const keepImage = (handle) => handles("readwrite", (s) => s.put(handle, "image")).catch(() => {});
export const keptImage = () => handles("readonly", (s) => s.get("image")).catch(() => undefined);

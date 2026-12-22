// The files that are not kept (PC-09): the disc's own files and its sound streams are read where they are on the disc
// image, and models are made by the disc tool when the engine opens them. The last few hundred megabytes of made files stay in a pack of their own.

import { Disc, Tree } from "./pack.js";

/** The most unpacked bytes held at once. */
const UNPACKED = 64e6;

const lines = (pack, path) => {
  const bytes = new Uint8Array(Math.max(0, pack.size(path)));
  pack.read(path, 0, bytes);
  return new TextDecoder().decode(bytes).split(/\r?\n/).filter(Boolean).map((l) => l.split("\t"));
};

const placeOf = (disc, name) => disc.entries.find((e) => e.path === name).offset;

/** ASSETS.DAT's files (`assets.txt`: name, offset, size, stored size), each unpacked when it is opened. */
export class Assets extends Tree {
  constructor(disc, shared, inflate) {
    super();
    this.disc = disc;
    this.inflate = inflate;
    this.open_ = new Map(); // the files last opened, oldest first
    const start = placeOf(disc, "ASSETS.DAT");
    for (const [name, offset, size, stored] of lines(shared, "engine/assets.txt")) this.addFile(`assets/${name}`, { offset: start + +offset, size: +size, stored: +stored, ms: 1 });
  }

  open(path) {
    const f = this.files.get(path);
    if (!f) return -1;
    let bytes = this.open_.get(path);
    this.open_.delete(path);
    if (!bytes) {
      bytes = new Uint8Array(f.stored);
      this.disc.read(f.offset, bytes);
      if (f.stored !== f.size) bytes = this.inflate(bytes, f.size);
    }
    this.open_.set(path, bytes);
    let held = 0;
    for (const b of this.open_.values()) held += b.length;
    for (const [p, b] of this.open_) {
      if (held <= UNPACKED || p === path) break;
      this.open_.delete(p);
      held -= b.length;
    }
    return bytes.length;
  }

  /** False when the file has to be opened again: unpacking may move the engine's memory, `out` with it. */
  read(path, offset, out) {
    const bytes = this.open_.get(path);
    if (!bytes || offset + out.length > bytes.length) return false;
    out.set(bytes.subarray(offset, offset + out.length));
    return true;
  }
}

/** The sound streams (`streams.txt`: name, offset, size in STREAMS.DAT). */
export function streams(disc, shared) {
  const start = placeOf(disc, "STREAMS.DAT");
  return new Disc(disc.read, lines(shared, "engine/audio/streams.txt").map(([name, offset, size]) => ({ path: `engine/audio/${name}`, offset: start + +offset, size: +size })));
}

/** The movies as they are on the disc; the engine decodes them (`mc3::movie`). */
export function movies(disc) {
  const files = disc.entries.filter((e) => /^VIDEO\/.+\.PSS$/i.test(e.path));
  return new Disc(disc.read, files.map(({ path, offset, size }) => ({ path: `engine/movies/${path.slice(6).toLowerCase()}`, offset, size })));
}

/** The files the tool makes (`on-demand.txt`: name, then the command). As a tree it is also where the tool writes. */
export class Maker extends Tree {
  constructor(disc, shared, cache) {
    super();
    this.disc = disc;
    this.cache = cache;
    /** Name → the command that makes it. */
    this.commands = new Map(lines(shared, "engine/on-demand.txt").map(([name, ...args]) => [`engine/${name}`, args]));
    /** What the cache had no room for, until the next command. */
    this.held = new Map();
    for (const name of this.commands.keys()) this.addFile(name, { size: 0, ms: 1 });
    this.addFolder("engine/props");
    disc.mount(this, "/data");
  }

  size(path) {
    const f = this.held.get(path);
    if (f) return f.length;
    const n = this.cache.size(path);
    if (n >= 0) return n;
    return this.folders.has(path) ? -2 : -1;
  }

  modified(path) {
    return this.cache.modified(path);
  }

  read(path, offset, out) {
    const f = this.held.get(path);
    if (!f) return this.cache.read(path, offset, out);
    if (offset + out.length > f.length) return false;
    out.set(f.subarray(offset, offset + out.length));
    return true;
  }

  /** The tool's output: its bookkeeping stays in memory. */
  put(path, bytes) {
    this.held.delete(path);
    if (!this.commands.has(path) || !this.cache.put(path, bytes)) this.held.set(path, bytes.slice());
    return true;
  }

  remove(path) {
    return this.held.delete(path) || this.cache.remove(path);
  }

  rename() {
    return false;
  }

  /** The file's size, once it is there; -1 when the disc has nothing for it. */
  open(path) {
    const n = this.size(path);
    if (n >= 0) return n;
    const command = this.commands.get(path);
    if (!command) return -1;
    this.held.clear();
    const begun = performance.now();
    if (!this.disc.run(command)) {
      console.warn(`${path}: ${this.disc.problems[0] ?? "nothing made"}`);
      this.commands.delete(path);
      this.remove(path);
    }
    this.cache.commit();
    console.log(`made ${path} from the disc in ${((performance.now() - begun) / 1000).toFixed(1)} s`);
    return Math.max(-1, this.size(path));
  }
}

// The engine's view of its files (PC-09): what `mc3_assets::fs` asks for, over the kept files, the disc image and the
// files made on demand at once. Names are looked up without regard to case, as Windows does for the desktop build. New
// files (saves, settings) go in the user's pack.

import { cleanPath } from "./pack.js";

export class Files {
  /** A later pack's file is taken before an earlier one's. */
  constructor(packs, user) {
    this.user = user;
    this.files = new Map(); // lower-case path → [pack, path]
    this.folders = new Map([["", new Map()]]); // lower-case path → lower-case name → name
    for (const pack of [...packs, user]) {
      for (const path of pack.files.keys()) this.#add(pack, path);
      for (const path of pack.folders.keys()) this.#addFolder(path);
    }
  }

  #addFolder(path) {
    const key = path.toLowerCase();
    if (this.folders.has(key)) return;
    this.folders.set(key, new Map());
    const cut = path.lastIndexOf("/");
    const parent = path.slice(0, Math.max(0, cut));
    this.#addFolder(parent);
    this.folders.get(parent.toLowerCase()).set(key.slice(cut + 1), path.slice(cut + 1) + "/");
  }

  #add(pack, path) {
    const key = path.toLowerCase();
    const cut = path.lastIndexOf("/");
    const parent = path.slice(0, Math.max(0, cut));
    this.#addFolder(parent);
    this.folders.get(parent.toLowerCase()).set(key.slice(cut + 1), path.slice(cut + 1));
    this.files.set(key, [pack, path]);
  }

  #drop(key) {
    if (!this.files.delete(key)) return;
    const cut = key.lastIndexOf("/");
    this.folders.get(key.slice(0, Math.max(0, cut)))?.delete(key.slice(cut + 1));
  }

  #find(path) {
    return this.files.get(cleanPath(path).toLowerCase());
  }

  /** 0 nothing, 1 a file, 2 a folder. */
  kind(path) {
    return this.#find(path) ? 1 : this.folders.has(cleanPath(path).toLowerCase()) ? 2 : 0;
  }

  /** The size of a file about to be read, unpacked or made first if need be; -1 without one. */
  open(path) {
    const f = this.#find(path);
    if (!f) return -1;
    const size = f[0].open(f[1]);
    if (size < 0) this.#drop(cleanPath(path).toLowerCase());
    return size;
  }

  read_at(path, offset, out) {
    const f = this.#find(path);
    return f ? f[0].read(f[1], offset, out) : false;
  }

  list(path) {
    return [...(this.folders.get(cleanPath(path).toLowerCase())?.values() ?? [])];
  }

  modified_ms(path) {
    const f = this.#find(path);
    return f ? f[0].modified(f[1]) : 0;
  }

  store(path, data) {
    path = cleanPath(path);
    try {
      if (!this.user.put(path, data)) return false;
      this.user.commit();
    } catch (e) {
      console.error(`${path}: ${e}`);
      return false;
    }
    this.#add(this.user, path);
    return true;
  }

  /** Only the user's own files are ever removed or renamed. */
  remove(path) {
    path = cleanPath(path);
    const f = this.#find(path);
    const gone = f ? (f[0] === this.user ? [f[1]] : []) : [...this.user.files.keys()].filter((p) => p.toLowerCase().startsWith(path.toLowerCase() + "/"));
    for (const p of gone) {
      this.user.remove(p);
      this.#drop(p.toLowerCase());
    }
    if (gone.length) this.user.commit();
    return gone.length > 0;
  }

  move_to(from, to) {
    const f = this.#find(from);
    to = cleanPath(to);
    if (!f || f[0] !== this.user) return false;
    if (this.#find(to)) this.remove(to);
    this.user.rename(f[1], to);
    this.#drop(f[1].toLowerCase());
    this.#add(this.user, to);
    this.user.commit();
    return true;
  }
}

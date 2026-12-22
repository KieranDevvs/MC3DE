// The browser build's game files (PC-09): one packed file in the browser's private storage, because a synchronous read
// needs a handle that was opened beforehand and there are thousands of files. A second file keeps the index.
//
// The handles are FileSystemSyncAccessHandle or anything with its read, write, getSize, truncate and flush.

/** `/` between the parts, `.` and `..` worked out, from the root. */
export function cleanPath(path) {
  const parts = [];
  for (const p of path.replaceAll("\\", "/").split("/")) {
    if (p === "" || p === ".") continue;
    if (p === "..") parts.pop();
    else parts.push(p);
  }
  return parts.join("/");
}

const parentOf = (path) => path.slice(0, Math.max(0, path.lastIndexOf("/")));

/** The files and folders of a set of paths; `Pack` and `Disc` say what a file is. */
export class Tree {
  files = new Map();
  folders = new Map([["", new Set()]]);

  addFolder(path) {
    if (this.folders.has(path)) return;
    this.folders.set(path, new Set());
    const parent = parentOf(path);
    this.addFolder(parent);
    this.folders.get(parent).add(path.slice(parent.length && parent.length + 1) + "/");
  }

  addFile(path, file) {
    if (!this.files.has(path)) {
      const parent = parentOf(path);
      this.addFolder(parent);
      this.folders.get(parent).add(path.slice(parent.length && parent.length + 1));
    }
    this.files.set(path, file);
  }

  dropFile(path) {
    if (!this.files.delete(path)) return false;
    const parent = parentOf(path);
    this.folders.get(parent).delete(path.slice(parent.length && parent.length + 1));
    return true;
  }

  /** -1 without one, -2 for a folder. */
  size(path) {
    return this.files.get(path)?.size ?? (this.folders.has(path) ? -2 : -1);
  }

  /** The size of a file about to be read; -1 without one. */
  open(path) {
    return this.files.get(path)?.size ?? -1;
  }

  modified(path) {
    return this.files.get(path)?.ms ?? 0;
  }

  list(path) {
    return [...(this.folders.get(path) ?? [])];
  }
}

export class Pack extends Tree {
  /** `data` and `index` are open handles. */
  constructor(data, index) {
    super();
    this.data = data;
    this.index = index;
    this.end = 0;
    const text = new Uint8Array(index.getSize());
    index.read(text, { at: 0 });
    let saved = [];
    try {
      saved = JSON.parse(new TextDecoder().decode(text)) ?? [];
    } catch {
      // A first start, or an index cut off half way: the files are made again.
    }
    for (const [path, at, size, room, ms] of saved) {
      this.addFile(path, { at, size, room, ms });
      this.end = Math.max(this.end, at + room);
    }
  }

  /** Fills `out` from `offset` in the file. */
  read(path, offset, out) {
    const f = this.files.get(path);
    if (!f || offset + out.length > f.size) return false;
    return this.data.read(out, { at: f.at + offset }) === out.length;
  }

  /** Keeps a file. Its own place is used again where it fits, so that a save written often does not grow the pack. */
  put(path, bytes, ms = Date.now()) {
    const old = this.files.get(path);
    const again = old && bytes.length <= old.room;
    const at = again ? old.at : this.end;
    const room = again ? old.room : old?.room ? Math.ceil((bytes.length * 1.5) / 4096) * 4096 : bytes.length;
    if (this.data.write(bytes, { at }) !== bytes.length) return false;
    if (!again) this.end = at + room;
    this.addFile(path, { at, size: bytes.length, room, ms });
    return true;
  }

  /** A file, or a folder with all that is in it. */
  remove(path) {
    if (this.dropFile(path)) return true;
    if (!this.folders.has(path)) return false;
    for (const p of [...this.files.keys()]) if (p.startsWith(path + "/")) this.dropFile(p);
    return true;
  }

  rename(from, to) {
    const f = this.files.get(from);
    if (!f) return false;
    this.dropFile(from);
    this.addFile(to, f);
    return true;
  }

  /** Writes the index: only what it names is there at the next start. */
  commit() {
    this.data.flush();
    const text = new TextEncoder().encode(JSON.stringify([...this.files].map(([p, f]) => [p, f.at, f.size, f.room, f.ms])));
    this.index.truncate(text.length);
    this.index.write(text, { at: 0 });
    this.index.flush();
  }
}

/** A pack of at most `limit` bytes: a new file takes the place of the oldest ones. */
export class Ring extends Pack {
  constructor(data, index, limit) {
    super(data, index);
    this.limit = limit;
    // The last file written is where the next one goes.
    const last = [...this.files.values()].reduce((a, f) => (f.ms >= (a?.ms ?? 0) ? f : a), null);
    this.next = last ? last.at + last.room : 0;
  }

  put(path, bytes) {
    this.dropFile(path);
    if (bytes.length > this.limit) return false;
    const at = this.next + bytes.length > this.limit ? 0 : this.next;
    for (const [p, f] of [...this.files]) if (f.at < at + bytes.length && at < f.at + f.room) this.dropFile(p);
    try {
      if (this.data.write(bytes, { at }) !== bytes.length) return false;
    } catch {
      // The browser gives no more storage: the ring stays as large as it is.
      this.limit = Math.max(0, Math.min(this.limit, this.data.getSize()));
      this.next = 0;
      return false;
    }
    this.addFile(path, { at, size: bytes.length, room: bytes.length, ms: Date.now() });
    this.next = at + bytes.length;
    return true;
  }
}

/** The files of the disc image: `readImage(offset, out)` reads the image itself. */
export class Disc extends Tree {
  constructor(readImage, entries) {
    super();
    this.readImage = readImage;
    for (const { path, offset, size } of entries) this.addFile(path, { offset, size, ms: 1 });
  }

  read(path, offset, out) {
    this.readImage(this.files.get(path).offset + offset, out);
    return true;
  }
}

// A `Tree` (pack.js) as a folder of the .NET runtime's own file system, so that the disc tool's ordinary file calls work
// in the browser (PC-09). A written file is held in memory until it is closed, then put in the pack.

import { cleanPath } from "./pack.js";

const FOLDER = 0o40777;
const FILE = 0o100666;

export function mountTree(FS, tree, at) {
  const pathOf = (node) => {
    const parts = [];
    for (let n = node; n.parent !== n; n = n.parent) parts.push(n.name);
    return parts.reverse().join("/");
  };
  const under = (node, name) => cleanPath(pathOf(node) + "/" + name);
  // Files being written: path → { bytes (with room to grow), size }.
  const open = new Map();
  const sizeOf = (path) => open.get(path)?.size ?? tree.size(path);

  const make = (parent, name, mode) => {
    const node = FS.createNode(parent, name, mode, 0);
    node.node_ops = nodeOps;
    node.stream_ops = streamOps;
    return node;
  };

  const writable = (path) => {
    let w = open.get(path);
    if (!w) {
      const size = Math.max(0, tree.size(path));
      w = { bytes: new Uint8Array(size), size, users: 0, changed: false };
      if (size) tree.read(path, 0, w.bytes);
      open.set(path, w);
    }
    return w;
  };
  const resize = (w, size) => {
    if (size > w.bytes.length) {
      const bigger = new Uint8Array(Math.max(size, w.bytes.length * 2));
      bigger.set(w.bytes.subarray(0, w.size));
      w.bytes = bigger;
    } else if (size < w.size) w.bytes.fill(0, size, w.size);
    w.size = size;
    w.changed = true;
  };
  const keep = (path, w) => {
    if (!tree.put(path, w.bytes.subarray(0, w.size))) throw new FS.ErrnoError(51); // no space left
    w.changed = false;
  };

  const nodeOps = {
    getattr(node) {
      const path = pathOf(node);
      const time = new Date(tree.modified(path));
      const size = Math.max(0, sizeOf(path));
      return { dev: 1, ino: node.id, mode: node.mode, nlink: 1, uid: 0, gid: 0, rdev: 0, size, atime: time, mtime: time, ctime: time, blksize: 4096, blocks: Math.ceil(size / 4096) };
    },
    setattr(node, attr) {
      if (attr.size === undefined) return;
      const path = pathOf(node);
      const w = writable(path);
      resize(w, attr.size);
      if (!w.users) {
        keep(path, w);
        open.delete(path);
      }
    },
    lookup(parent, name) {
      const size = sizeOf(under(parent, name));
      if (size === -1) throw new FS.ErrnoError(44); // no such file
      return make(parent, name, size === -2 ? FOLDER : FILE);
    },
    mknod(parent, name, mode) {
      const path = under(parent, name);
      if (FS.isDir(mode)) tree.addFolder(path);
      else tree.put(path, new Uint8Array(0));
      return make(parent, name, FS.isDir(mode) ? FOLDER : FILE);
    },
    rename(node, parent, name) {
      const to = under(parent, name);
      if (!tree.rename(pathOf(node), to)) throw new FS.ErrnoError(44);
      node.name = name;
    },
    unlink(parent, name) {
      tree.remove(under(parent, name));
    },
    rmdir(parent, name) {
      tree.remove(under(parent, name));
    },
    readdir(node) {
      return [".", "..", ...tree.list(pathOf(node)).map((n) => n.replace(/\/$/, ""))];
    },
  };

  const streamOps = {
    open(stream) {
      stream.treePath = pathOf(stream.node);
      if (FS.isFile(stream.node.mode) && (stream.flags & 3) !== 0) {
        stream.written = writable(stream.treePath);
        stream.written.users++;
      }
    },
    close(stream) {
      const w = stream.written;
      if (!w) return;
      if (w.changed) keep(stream.treePath, w);
      if (--w.users === 0) open.delete(stream.treePath);
    },
    read(stream, buffer, offset, length, position) {
      const w = open.get(stream.treePath);
      const size = w ? w.size : tree.size(stream.treePath);
      const n = Math.max(0, Math.min(length, size - position));
      if (n === 0) return 0;
      const out = new Uint8Array(buffer.buffer, buffer.byteOffset + offset, n);
      if (w) out.set(w.bytes.subarray(position, position + n));
      else tree.read(stream.treePath, position, out);
      return n;
    },
    write(stream, buffer, offset, length, position) {
      const w = stream.written;
      if (position + length > w.size) resize(w, position + length);
      w.bytes.set(new Uint8Array(buffer.buffer, buffer.byteOffset + offset, length), position);
      w.changed = true;
      return length;
    },
    llseek(stream, offset, whence) {
      const base = whence === 1 ? stream.position : whence === 2 ? Math.max(0, sizeOf(stream.treePath)) : 0;
      if (base + offset < 0) throw new FS.ErrnoError(28); // invalid argument
      return base + offset;
    },
  };

  FS.mkdirTree(at);
  FS.mount({ mount: (m) => { const root = FS.createNode(null, "/", FOLDER, 0); root.node_ops = nodeOps; root.stream_ops = streamOps; return root; } }, {}, at);
}

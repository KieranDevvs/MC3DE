// The disc tool (the desktop's `mc3de`) on the user's disc image, in a worker (PC-09). The image is only read, a piece at
// a time; nothing leaves the browser.

import { Disc } from "./pack.js";
import { mountTree } from "./mount.js";
import { dotnet } from "./tool/_framework/dotnet.js";

const AHEAD = 1 << 20;

/** Reads the image; short reads come out of the last megabyte read. */
export function imageReader(file) {
  const reader = new FileReaderSync();
  let at = 0;
  let near = new Uint8Array(0);
  return (offset, out) => {
    if (out.length >= AHEAD) {
      out.set(new Uint8Array(reader.readAsArrayBuffer(file.slice(offset, offset + out.length))));
      return;
    }
    if (offset < at || offset + out.length > at + near.length) {
      at = offset;
      near = new Uint8Array(reader.readAsArrayBuffer(file.slice(offset, offset + AHEAD)));
    }
    out.set(near.subarray(offset - at, offset - at + out.length));
  };
}

/** Checks the disc and mounts it at /game, where setup extracts it to on the desktop. Throws when it is another disc. */
export async function openDisc(file, onLine) {
  const problems = [];
  const lines = [];
  const runtime = await dotnet
    .withModuleConfig({
      print: (line) => (lines.push(line), onLine?.(line)),
      printErr: (line) => (problems.push(line), console.warn(line)),
    })
    .create();
  const FS = runtime.Module.FS;
  const read = imageReader(file);
  mountTree(FS, new Disc(read, [{ path: "disc.iso", offset: 0, size: file.size }]), "/image");
  // The first command runs as the program's start, which the later ones need to have been.
  if ((await runtime.runMain("mc3de", ["disc", "/image/disc.iso"])) !== 0) throw new Error(problems[0] ?? "The disc image could not be read.");
  const entries = lines
    .map((l) => l.split("\t"))
    .filter((l) => l.length === 3)
    .map(([path, offset, size]) => ({ path, offset: +offset, size: +size }));
  mountTree(FS, new Disc(read, entries), "/game");
  const { Run, Tidy } = (await runtime.getAssemblyExports("mc3de")).MC3DE.Web.Tool;
  return {
    entries,
    read,
    mount: (tree, at) => mountTree(FS, tree, at),
    /** Runs one command to its end; false with the reason in `problems` when it failed. */
    run(args) {
      problems.length = 0;
      try {
        return Run(args) === 0;
      } catch (e) {
        problems.push(String(e?.message ?? e));
        return false;
      } finally {
        Tidy();
      }
    },
    problems,
  };
}

"""List or extract files from a PS2 disc image, including dual-layer (DVD-9) discs.

On a dual-layer PS2 DVD each layer carries its own ISO 9660 filesystem.
Layer 0 is a normal ISO; its Primary Volume Descriptor's VolumeSpaceSize
gives the layer-0 size in sectors (L0). Layer 1 starts at sector L0 - 16,
and every sector number in its filesystem counts from that start. Standard
tools such as 7-Zip read only layer 0.

Usage:
    python tools/iso/ps2iso.py list    <image.iso>
    python tools/iso/ps2iso.py extract <image.iso> <out_dir>
"""
import argparse
import os
import struct
import sys

# Makes the calls do nothing where claude-progress is not installed.
_bytecode, sys.dont_write_bytecode = sys.dont_write_bytecode, True
try:
    sys.path.insert(0, os.environ["CLAUDE_PROGRESS_DIR"]); from claude_progress import claude_progress
except Exception:
    def claude_progress(*args): pass
finally:
    sys.dont_write_bytecode = _bytecode

SECTOR = 2048


class Entry:
    def __init__(self, layer, path, lba, size):
        self.layer, self.path, self.lba, self.size = layer, path, lba, size


def read_pvd(f, base):
    """Return (volume_space_size, root_lba, root_size) for the volume at `base`, or None."""
    f.seek((base + 16) * SECTOR)
    pvd = f.read(SECTOR)
    if pvd[0] != 1 or pvd[1:6] != b"CD001":
        return None
    space = struct.unpack_from("<I", pvd, 80)[0]
    root = pvd[156:156 + 34]
    return space, struct.unpack_from("<I", root, 2)[0], struct.unpack_from("<I", root, 10)[0]


def walk(f, base, lba, size, prefix, layer, out):
    f.seek((base + lba) * SECTOR)
    data = f.read(size)
    pos = 0
    while pos < len(data):
        n = data[pos]
        if n == 0:  # records never span sectors; skip to the next one
            pos = (pos // SECTOR + 1) * SECTOR
            continue
        rec = data[pos:pos + n]
        pos += n
        ext, length, flags = struct.unpack_from("<I", rec, 2)[0], struct.unpack_from("<I", rec, 10)[0], rec[25]
        name = rec[33:33 + rec[32]]
        if name in (b"\x00", b"\x01"):
            continue
        name = name.decode("ascii", "replace").split(";")[0]
        path = f"{prefix}/{name}" if prefix else name
        if flags & 2:
            walk(f, base, ext, length, path, layer, out)
        else:
            out.append(Entry(layer, path, base + ext, length))


def scan(image):
    entries = []
    with open(image, "rb") as f:
        disc_size = os.fstat(f.fileno()).st_size // SECTOR
        l0 = read_pvd(f, 0)
        if not l0:
            raise SystemExit("No ISO 9660 volume found at sector 16.")
        space, root, rsize = l0
        walk(f, 0, root, rsize, "", 0, entries)
        if disc_size > space:  # more data after layer 0: look for layer 1
            base = space - 16
            l1 = read_pvd(f, base)
            if l1:
                walk(f, base, l1[1], l1[2], "", 1, entries)
    return entries


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("command", choices=["list", "extract"])
    ap.add_argument("image")
    ap.add_argument("out_dir", nargs="?")
    a = ap.parse_args()
    entries = scan(a.image)

    if a.command == "list":
        for e in entries:
            print(f"L{e.layer} {e.lba:>9} {e.size:>12}  {e.path}")
        print(f"{len(entries)} files, {sum(e.size for e in entries):,} bytes")
        return

    if not a.out_dir:
        raise SystemExit("extract needs an output directory")
    total = sum(e.size for e in entries)
    done = 0
    with open(a.image, "rb") as f:
        for e in entries:
            dest = os.path.join(a.out_dir, *e.path.split("/"))
            os.makedirs(os.path.dirname(dest), exist_ok=True)
            f.seek(e.lba * SECTOR)
            left = e.size
            with open(dest, "wb") as o:
                while left:
                    chunk = f.read(min(left, 32 * 1024 * 1024))
                    if not chunk:
                        raise SystemExit(f"Image ended early while reading {e.path}")
                    o.write(chunk)
                    left -= len(chunk)
                    done += len(chunk)
                    claude_progress("-n", "extract-iso", f"{done / 2**30:.2f}G/{total / 2**30:.2f}G", e.path)
    claude_progress("-n", "extract-iso", "done", f"{len(entries)} files")
    print(f"Extracted {len(entries)} files ({total:,} bytes) to {a.out_dir}")


if __name__ == "__main__":
    main()

"""PINE client for a running PCSX2 (EmuCore EnablePINE = true, slot 28011 on 127.0.0.1).

Reads and writes the emulated PS2's EE memory by address, so the exe's globals (e.g. DAT_00619B10) can be checked
against the static traces. Protocol: each message is u32 total size (little-endian, including itself) followed by
one or more commands (u8 opcode + arguments); the reply is u32 size, u8 result (0 = ok) and the commands' results.

Usage:
  python tools/pine.py status | title | id | version
  python tools/pine.py read32 ADDR [COUNT]      words from ADDR (hex)
  python tools/pine.py readf ADDR [COUNT]       floats
  python tools/pine.py ptr ADDR OFFSET [KIND]   *(u32*)ADDR + OFFSET, read as u8/u32/f32 (KIND, default u32)
  python tools/pine.py dump ADDR LEN OUT        raw bytes to a file
  python tools/pine.py write32 ADDR VALUE
  python tools/pine.py save SLOT | load SLOT    PCSX2 save-state slots
"""
import socket
import struct
import sys

HOST, PORT = "127.0.0.1", 28011
READ8, READ16, READ32, READ64 = 0, 1, 2, 3
WRITE8, WRITE16, WRITE32, WRITE64 = 4, 5, 6, 7
VERSION, SAVE, LOAD, TITLE, ID, UUID, GAMEVER, STATUS = 8, 9, 10, 11, 12, 13, 14, 15
# Commands per message: the PCSX2 buffer is 650000 bytes; keep replies well inside it.
BATCH = 4096


class Pine:
    def __init__(self, host=HOST, port=PORT, timeout=10.0):
        self.s = socket.create_connection((host, port), timeout=timeout)

    def close(self):
        self.s.close()

    def _recv(self, n):
        b = b""
        while len(b) < n:
            c = self.s.recv(n - len(b))
            if not c:
                raise ConnectionError("PINE connection closed")
            b += c
        return b

    def call(self, body: bytes) -> bytes:
        self.s.sendall(struct.pack("<I", len(body) + 4) + body)
        size = struct.unpack("<I", self._recv(4))[0]
        rest = self._recv(size - 4)
        if rest[0] != 0:
            raise RuntimeError(f"PINE command failed (result {rest[0]:#x})")
        return rest[1:]

    def read(self, addr: int, length: int) -> bytes:
        """Bytes from EE memory, read as batched 64-bit words (plus 8-bit reads for the tail)."""
        out = bytearray()
        a, end = addr, addr + length
        while a < end:
            cmds, sizes = [], []
            while a < end and len(cmds) < BATCH:
                if end - a >= 8 and a % 8 == 0:
                    cmds.append(struct.pack("<BI", READ64, a)); sizes.append(8); a += 8
                elif end - a >= 4 and a % 4 == 0:
                    cmds.append(struct.pack("<BI", READ32, a)); sizes.append(4); a += 4
                else:
                    cmds.append(struct.pack("<BI", READ8, a)); sizes.append(1); a += 1
            r = self.call(b"".join(cmds))
            out += r[: sum(sizes)]
        return bytes(out)

    def u32(self, addr):
        return struct.unpack("<I", self.call(struct.pack("<BI", READ32, addr)))[0]

    def f32(self, addr):
        return struct.unpack("<f", struct.pack("<I", self.u32(addr)))[0]

    def u8(self, addr):
        return self.call(struct.pack("<BI", READ8, addr))[0]

    def write32(self, addr, value):
        self.call(struct.pack("<BII", WRITE32, addr, value & 0xFFFFFFFF))

    def string(self, op):
        r = self.call(bytes([op]))
        n = struct.unpack("<I", r[:4])[0]
        return r[4 : 4 + n].rstrip(b"\0").decode("utf-8", "replace")

    def status(self):
        return ["running", "paused", "shutdown"][struct.unpack("<I", self.call(bytes([STATUS])))[0]]

    def save(self, slot):
        self.call(bytes([SAVE, slot]))

    def load(self, slot):
        self.call(bytes([LOAD, slot]))


def main(argv):
    if not argv:
        print(__doc__)
        return 1
    p = Pine()
    cmd, args = argv[0], argv[1:]
    h = lambda s: int(s, 16)
    if cmd == "status":
        print(p.status())
    elif cmd in ("title", "id", "version"):
        print(p.string({"title": TITLE, "id": ID, "version": VERSION}[cmd]))
    elif cmd in ("read32", "readf"):
        addr, n = h(args[0]), int(args[1]) if len(args) > 1 else 1
        data = p.read(addr, 4 * n)
        for i in range(n):
            w = data[4 * i : 4 * i + 4]
            v = struct.unpack("<f", w)[0] if cmd == "readf" else f"{struct.unpack('<I', w)[0]:#010x}"
            print(f"{addr + 4 * i:#010x}: {v}")
    elif cmd == "ptr":
        base = p.u32(h(args[0]))
        a = base + h(args[1])
        kind = args[2] if len(args) > 2 else "u32"
        v = {"u8": p.u8, "u32": lambda x: f"{p.u32(x):#010x}", "f32": p.f32}[kind](a)
        print(f"*{h(args[0]):#x} = {base:#010x}; +{h(args[1]):#x} ({a:#010x}) = {v}")
    elif cmd == "dump":
        data = p.read(h(args[0]), int(args[1], 0))
        open(args[2], "wb").write(data)
        print(f"{len(data)} bytes -> {args[2]}")
    elif cmd == "write32":
        p.write32(h(args[0]), int(args[1], 0))
    elif cmd == "save":
        p.save(int(args[0]))
    elif cmd == "load":
        p.load(int(args[0]))
    else:
        print(__doc__)
        return 1
    p.close()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

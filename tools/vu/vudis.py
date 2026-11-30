"""VU1 microcode extractor and disassembler for the game executable.

Microprograms are uploaded with VIF MPG packets in the ELF's .vutext section. A program starts with an
MPG at address 0 and continues while the next MPG loads at the end of the previous one.

Usage:
    python -I tools/vu/vudis.py list   game/SLES_537.17
    python -I tools/vu/vudis.py dis    game/SLES_537.17 <program#> [start] [count]
    python -I tools/vu/vudis.py grep   game/SLES_537.17 <regex>         (search all disassembly)

Encoding follows the PS2 VU User's Manual; lower special ops use the (bits 10..6, bits 1..0) tables.
"""
import re
import struct
import sys

DEST = lambda d: "".join(c for c, b in zip("xyzw", (8, 4, 2, 1)) if d & b)
BC = "xyzw"


def sections(elf):
    shoff = struct.unpack_from("<I", elf, 32)[0]
    shnum, shstr = struct.unpack_from("<HH", elf, 48)
    stroff = struct.unpack_from("<10I", elf, shoff + 40 * shstr)[4]
    for i in range(shnum):
        nm, _t, _f, addr, off, size = struct.unpack_from("<6I", elf, shoff + 40 * i)
        yield elf[stroff + nm:elf.index(b"\0", stroff + nm)].decode(), addr, off, size


def programs(elf):
    """Returns a list of (va_of_first_mpg, bytes_of_code) per microprogram."""
    vt = next(s for s in sections(elf) if s[0] == ".vutext")
    data = elf[vt[2]:vt[2] + vt[3]]
    progs, cur, cur_va, expect = [], b"", 0, None
    i = 0
    while i + 4 <= len(data):
        w = struct.unpack_from("<I", data, i)[0]
        if (w >> 24) & 0x7F == 0x4A:
            num = (w >> 16) & 0xFF or 256
            addr = w & 0xFFFF
            code = data[i + 4:i + 4 + num * 8]
            if addr == 0 or addr != expect:
                if cur:
                    progs.append((cur_va, cur))
                cur, cur_va = b"", vt[1] + i
            cur += code
            expect = addr + num
            i += 4 + num * 8
            continue
        i += 4
    if cur:
        progs.append((cur_va, cur))
    return progs


def s11(x):
    x &= 0x7FF
    return x - 0x800 if x & 0x400 else x


def lower(w, pc):
    op = w >> 25
    it, is_, id_ = (w >> 16) & 31, (w >> 11) & 31, (w >> 6) & 31
    dest = DEST((w >> 21) & 15)
    imm11 = s11(w)
    tgt = lambda: f"{pc + 1 + imm11:#06x}"
    if op == 0x40:
        f = w & 0x3F
        if f == 0x30: return f"iadd vi{id_}, vi{is_}, vi{it}"
        if f == 0x31: return f"isub vi{id_}, vi{is_}, vi{it}"
        if f == 0x32:
            imm5 = id_ - 32 if id_ & 16 else id_
            return f"iaddi vi{it}, vi{is_}, {imm5}"
        if f == 0x34: return f"iand vi{id_}, vi{is_}, vi{it}"
        if f == 0x35: return f"ior vi{id_}, vi{is_}, vi{it}"
        if f >= 0x3C:
            k = (((w >> 6) & 31) << 2) | (w & 3)
            t = {
                0x30: f"move.{dest} vf{it}, vf{is_}", 0x31: f"mr32.{dest} vf{it}, vf{is_}",
                0x34: f"lqi.{dest} vf{it}, (vi{is_}++)", 0x35: f"sqi.{dest} vf{is_}, (vi{it}++)",
                0x36: f"lqd.{dest} vf{it}, (--vi{is_})", 0x37: f"sqd.{dest} vf{is_}, (--vi{it})",
                0x38: f"div Q, vf{is_}{BC[(w >> 21) & 3]}, vf{it}{BC[(w >> 23) & 3]}",
                0x39: f"sqrt Q, vf{it}{BC[(w >> 23) & 3]}",
                0x3A: f"rsqrt Q, vf{is_}{BC[(w >> 21) & 3]}, vf{it}{BC[(w >> 23) & 3]}",
                0x3B: "waitq",
                0x3C: f"mtir vi{it}, vf{is_}{BC[(w >> 21) & 3]}", 0x3D: f"mfir.{dest} vf{it}, vi{is_}",
                0x3E: f"ilwr.{dest} vi{it}, (vi{is_})", 0x3F: f"iswr.{dest} vi{it}, (vi{is_})",
                0x40: f"rnext.{dest} vf{it}, R", 0x41: f"rget.{dest} vf{it}, R",
                0x42: f"rinit R, vf{is_}{BC[(w >> 21) & 3]}", 0x43: f"rxor R, vf{is_}{BC[(w >> 21) & 3]}",
                0x64: f"mfp.{dest} vf{it}, P", 0x68: f"xtop vi{it}", 0x69: f"xitop vi{it}",
                0x6C: f"xgkick vi{is_}",
                0x70: f"esadd P, vf{is_}", 0x71: f"ersadd P, vf{is_}", 0x72: f"eleng P, vf{is_}",
                0x73: f"erleng P, vf{is_}", 0x74: f"eatanxy P, vf{is_}", 0x75: f"eatanxz P, vf{is_}",
                0x76: f"esum P, vf{is_}", 0x78: f"esqrt P, vf{is_}{BC[(w >> 21) & 3]}",
                0x79: f"ersqrt P, vf{is_}{BC[(w >> 21) & 3]}", 0x7A: f"ercpr P, vf{is_}{BC[(w >> 21) & 3]}",
                0x7B: "waitp", 0x7C: f"esin P, vf{is_}{BC[(w >> 21) & 3]}",
                0x7D: f"eatan P, vf{is_}{BC[(w >> 21) & 3]}", 0x7E: f"eexp P, vf{is_}{BC[(w >> 21) & 3]}",
            }.get(k)
            if t is not None:
                return "nop" if t == "move. vf0, vf0" else t
        return f"lower? {w:#010x}"
    imm15 = (((w >> 21) & 15) << 11) | (w & 0x7FF)
    imm12 = (((w >> 21) & 1) << 11) | (w & 0x7FF)
    return {
        0x00: f"lq.{dest} vf{it}, {imm11}(vi{is_})", 0x01: f"sq.{dest} vf{is_}, {imm11}(vi{it})",
        0x04: f"ilw.{dest} vi{it}, {imm11}(vi{is_})", 0x05: f"isw.{dest} vi{it}, {imm11}(vi{is_})",
        0x08: f"iaddiu vi{it}, vi{is_}, {imm15:#x}", 0x09: f"isubiu vi{it}, vi{is_}, {imm15:#x}",
        0x10: f"fceq vi1, {w & 0xFFFFFF:#x}", 0x11: f"fcset {w & 0xFFFFFF:#x}",
        0x12: f"fcand vi1, {w & 0xFFFFFF:#x}", 0x13: f"fcor vi1, {w & 0xFFFFFF:#x}",
        0x14: f"fseq vi{it}, {imm12:#x}", 0x15: f"fsset {imm12:#x}",
        0x16: f"fsand vi{it}, {imm12:#x}", 0x17: f"fsor vi{it}, {imm12:#x}",
        0x18: f"fmeq vi{it}, vi{is_}", 0x1A: f"fmand vi{it}, vi{is_}", 0x1B: f"fmor vi{it}, vi{is_}",
        0x1C: f"fcget vi{it}",
        0x20: f"b {tgt()}", 0x21: f"bal vi{it}, {tgt()}", 0x24: f"jr vi{is_}", 0x25: f"jalr vi{it}, vi{is_}",
        0x28: f"ibeq vi{it}, vi{is_}, {tgt()}", 0x29: f"ibne vi{it}, vi{is_}, {tgt()}",
        0x2C: f"ibltz vi{is_}, {tgt()}", 0x2D: f"ibgtz vi{is_}, {tgt()}",
        0x2E: f"iblez vi{is_}, {tgt()}", 0x2F: f"ibgez vi{is_}, {tgt()}",
    }.get(op, f"lower? {w:#010x}")


UPPER_BC = ["add", "sub", "madd", "msub", "max", "mini", "mul"]
UPPER_MAIN = {0x1C: "mulq", 0x1D: "maxi", 0x1E: "muli", 0x1F: "minii", 0x20: "addq", 0x21: "maddq",
              0x22: "addi", 0x23: "maddi", 0x24: "subq", 0x25: "msubq", 0x26: "subi", 0x27: "msubi",
              0x28: "add", 0x29: "madd", 0x2A: "mul", 0x2B: "max", 0x2C: "sub", 0x2D: "msub",
              0x2E: "opmsub", 0x2F: "mini"}
UPPER_SPECIAL = {0x10: "itof0", 0x11: "itof4", 0x12: "itof12", 0x13: "itof15",
                 0x14: "ftoi0", 0x15: "ftoi4", 0x16: "ftoi12", 0x17: "ftoi15",
                 0x1C: "mulaq", 0x1D: "abs", 0x1E: "mulai", 0x1F: "clip", 0x20: "addaq", 0x21: "maddaq",
                 0x22: "addai", 0x23: "maddai", 0x24: "subaq", 0x25: "msubaq", 0x26: "subai", 0x27: "msubai",
                 0x28: "adda", 0x29: "madda", 0x2A: "mula", 0x2C: "suba", 0x2D: "msuba", 0x2E: "opmula",
                 0x2F: "nop"}
UPPER_SPECIAL_BC = ["adda", "suba", "madda", "msuba", None, None, "mula"]


def upper(w):
    flags = "".join(f for f, b in zip("IEMDT", (31, 30, 29, 28, 27)) if (w >> b) & 1)
    op = w & 0x3F
    ft, fs, fd = (w >> 16) & 31, (w >> 11) & 31, (w >> 6) & 31
    dest = DEST((w >> 21) & 15)
    bc = BC[w & 3]
    if op < 0x1C:
        txt = f"{UPPER_BC[op >> 2]}{bc}.{dest} vf{fd}, vf{fs}, vf{ft}{bc}"
    elif op in UPPER_MAIN:
        txt = f"{UPPER_MAIN[op]}.{dest} vf{fd}, vf{fs}" + ("" if op < 0x28 else f", vf{ft}")
    elif op >= 0x3C:
        k = (fd << 2) | (op & 3)
        if k < 0x10 or 0x18 <= k < 0x1C:
            name = UPPER_SPECIAL_BC[k >> 2]
            txt = f"{name}{bc}.{dest} ACC, vf{fs}, vf{ft}{bc}"
        else:
            name = UPPER_SPECIAL.get(k, f"upper?{w:#010x}")
            txt = "nop" if name == "nop" else (
                f"clipw.xyz vf{fs}, vf{ft}w" if name == "clip" else f"{name}.{dest} vf{ft}, vf{fs}")
    else:
        txt = f"upper? {w:#010x}"
    return txt, flags


def disassemble(code, start=0, count=None):
    n = len(code) // 8
    end = n if count is None else min(n, start + count)
    for pc in range(start, end):
        lo, hi = struct.unpack_from("<II", code, pc * 8)
        up, flags = upper(hi)
        if "I" in flags:
            lo_txt = f"loi {struct.unpack('<f', struct.pack('<I', lo))[0]:.6g}"
        else:
            lo_txt = lower(lo, pc)
        yield pc, f"{pc:#06x}  {flags:3} {up:<34} {lo_txt}"


def main():
    cmd, path = sys.argv[1], sys.argv[2]
    elf = open(path, "rb").read()
    progs = programs(elf)
    if cmd == "list":
        for k, (va, code) in enumerate(progs):
            print(f"program {k:2}: va {va:#x}, {len(code) // 8} instructions")
    elif cmd == "dis":
        k = int(sys.argv[3])
        start = int(sys.argv[4], 0) if len(sys.argv) > 4 else 0
        count = int(sys.argv[5], 0) if len(sys.argv) > 5 else None
        for _, line in disassemble(progs[k][1], start, count):
            print(line)
    elif cmd == "grep":
        rx = re.compile(sys.argv[3])
        for k, (_va, code) in enumerate(progs):
            for _, line in disassemble(code):
                if rx.search(line):
                    print(f"p{k:2} {line}")


if __name__ == "__main__":
    main()

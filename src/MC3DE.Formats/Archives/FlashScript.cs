using System.Text;

namespace MC3DE.Formats.Archives;

/// <summary>
/// Disassembler for the Flash packs' ActionScript (the VM FUN_00211720, docs/formats/flash.md "ActionScript"): a
/// script is a u16 (1 in the packs) followed by SWF action records — an opcode byte, and for opcodes with bit 7 a u16
/// length and that many operand bytes — ending at opcode 0.
/// </summary>
public static class FlashScript
{
    /// <summary>The opcodes FUN_00211720 executes, by SWF name; any other opcode is skipped.</summary>
    public static readonly IReadOnlyDictionary<int, string> Names = new Dictionary<int, string>
    {
        [0x04] = "NextFrame", [0x05] = "PrevFrame", [0x06] = "Play", [0x07] = "Stop",
        [0x0A] = "Add", [0x0B] = "Subtract", [0x0C] = "Multiply", [0x0D] = "Divide", [0x0E] = "Equals", [0x0F] = "Less",
        [0x10] = "And", [0x11] = "Or", [0x12] = "Not", [0x13] = "StringEquals", [0x14] = "StringLength",
        [0x15] = "StringExtract", [0x17] = "Pop", [0x18] = "ToInteger", [0x1C] = "GetVariable", [0x1D] = "SetVariable",
        [0x21] = "StringAdd", [0x26] = "Trace", [0x29] = "StringLess", [0x30] = "RandomNumber", [0x31] = "MBStringLength",
        [0x32] = "CharToAscii", [0x33] = "AsciiToChar", [0x34] = "GetTime", [0x35] = "MBStringExtract",
        [0x36] = "MBCharToAscii", [0x37] = "MBAsciiToChar", [0x3C] = "DefineLocal", [0x3F] = "Modulo",
        [0x40] = "NewObject", [0x41] = "DefineLocal2", [0x44] = "TypeOf", [0x47] = "Add2", [0x48] = "Less2",
        [0x49] = "Equals2", [0x4C] = "PushDuplicate", [0x4D] = "StackSwap", [0x4E] = "GetMember", [0x4F] = "SetMember",
        [0x50] = "Increment", [0x51] = "Decrement", [0x52] = "CallMethod", [0x60] = "BitAnd", [0x61] = "BitOr",
        [0x62] = "BitXor", [0x63] = "BitLShift", [0x64] = "BitRShift", [0x65] = "BitURShift", [0x67] = "Greater",
        [0x81] = "GotoFrame", [0x88] = "ConstantPool", [0x96] = "Push", [0x99] = "Jump", [0x9D] = "If",
    };

    /// <summary>Disassembles the script whose record starts at `code` (the u16 prefix first).</summary>
    public static List<string> Disassemble(FlashPack pack, uint code)
    {
        var lines = new List<string>();
        var pool = new List<string>();
        uint a = code + 2;
        for (int guard = 0; guard < 100000; guard++)
        {
            int op = pack.U8(a);
            if (op == 0) break;
            int len = 0;
            uint body = a + 1;
            if ((op & 0x80) != 0) { len = pack.U16(a + 1); body = a + 3; }
            string name = Names.TryGetValue(op, out var n) ? n : $"op_{op:X2}";
            string arg = "";
            switch (op)
            {
                case 0x81: arg = pack.U16(body).ToString(); break;
                case 0x99:
                case 0x9D: arg = $"{(short)pack.U16(body):+#;-#;0} -> {a - code + 3 + len + (short)pack.U16(body):X}"; break;
                case 0x88:
                {
                    pool.Clear();
                    int count = pack.U16(body);
                    uint s = body + 2;
                    for (int i = 0; i < count; i++)
                    {
                        string str = CString(pack, s);
                        pool.Add(str);
                        s += (uint)Encoding.UTF8.GetByteCount(str) + 1;
                    }
                    arg = string.Join(", ", pool.Select((x, i) => $"c{i}=\"{x}\""));
                    break;
                }
                case 0x96: arg = string.Join(", ", PushItems(pack, body, len, pool)); break;
            }
            lines.Add($"{a - code:X4} {name} {arg}".TrimEnd());
            a = body + (uint)len;
        }
        return lines;
    }

    /// <summary>A push's items (types: 0 string, 1 float, 2 null, 3 undefined, 4 register, 5 bool, 6 double stored
    /// high word first, 7 int, 8 / 9 constant-pool index, u8 / u16).</summary>
    private static IEnumerable<string> PushItems(FlashPack pack, uint p, int len, List<string> pool)
    {
        uint end = p + (uint)len;
        while (p < end)
        {
            int type = pack.U8(p++);
            switch (type)
            {
                case 0: { var s = CString(pack, p); p += (uint)Encoding.UTF8.GetByteCount(s) + 1; yield return $"\"{s}\""; break; }
                case 1: yield return pack.F32(p).ToString("R"); p += 4; break;
                case 2: yield return "null"; break;
                case 3: yield return "undefined"; break;
                case 4: yield return $"r{pack.U8(p)}"; p += 1; break;
                case 5: yield return pack.U8(p) != 0 ? "true" : "false"; p += 1; break;
                case 6:
                {
                    ulong bits = (ulong)pack.U32(p) << 32 | pack.U32(p + 4);
                    yield return BitConverter.Int64BitsToDouble((long)bits).ToString("R");
                    p += 8;
                    break;
                }
                case 7: yield return ((int)pack.U32(p)).ToString(); p += 4; break;
                case 8: { int i = pack.U8(p); p += 1; yield return i < pool.Count ? $"\"{pool[i]}\"" : $"c{i}"; break; }
                case 9: { int i = pack.U16(p); p += 2; yield return i < pool.Count ? $"\"{pool[i]}\"" : $"c{i}"; break; }
                default: yield return $"?type{type}"; p = end; break;
            }
        }
    }

    private static string CString(FlashPack pack, uint a)
    {
        var b = new List<byte>();
        while (pack.U8(a) != 0 && b.Count < 4096) b.Add(pack.U8(a++));
        return Encoding.UTF8.GetString(b.ToArray());
    }

    /// <summary>Every script of a pack: the root's and each sprite's do-action records (kind 3, +0x0C), the clip
    /// events of place records (kind 1, +0x20) and the button conditions (kind 3 characters, 8-byte records at +0x10,
    /// count u8 +0x0A, script at +4), with a label.</summary>
    public static IEnumerable<(string Label, uint Code)> All(FlashPack pack)
    {
        IEnumerable<(string, uint)> Timeline(uint sprite, string name)
        {
            var frames = pack.Frames(sprite);
            for (int f = 0; f < frames.Count; f++)
                foreach (var r in frames[f])
                {
                    if (r.Kind == 3 && pack.U32(r.Address + 0x0C) != 0) yield return ($"{name} frame {f}", pack.U32(r.Address + 0x0C));
                    if (r.Kind == 1)
                    {
                        // Clip events (FUN_00212C80): +0x1C count, +0x20 12-byte entries {u32 event bits (1 CLIP_LOAD,
                        // 2 CLIP_FRAME), +4 the script}; +0x24 is the instance name, not code.
                        uint events = pack.U32(r.Address + 0x20);
                        uint nameAddr = pack.U32(r.Address + 0x24);
                        string inst = nameAddr == 0 ? "" : $" \"{CString(pack, nameAddr)}\"";
                        for (int i = 0; i < (int)pack.U32(r.Address + 0x1C) && events != 0; i++)
                        {
                            uint e = events + (uint)(12 * i);
                            if (pack.U32(e + 4) != 0) yield return ($"{name} frame {f} clip depth {pack.U16(r.Address + 0x0C)}{inst} events 0x{pack.U32(e):X}", pack.U32(e + 4));
                        }
                    }
                }
        }
        foreach (var s in Timeline(pack.Base, "root")) yield return s;
        foreach (var c in pack.Characters)
        {
            if (c.Kind == 2)
                foreach (var s in Timeline(c.Address, $"sprite {c.Id}")) yield return s;
            if (c.Kind == 3)
            {
                uint conds = pack.U32(c.Address + 0x10);
                for (int i = 0; i < pack.U8(c.Address + 0x0A); i++)
                {
                    uint script = pack.U32(conds + (uint)(8 * i) + 4);
                    if (script != 0) yield return ($"button {c.Id} condition 0x{pack.U16(conds + (uint)(8 * i)):X4}", script);
                }
            }
        }
    }
}

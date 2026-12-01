using System.Buffers.Binary;
using System.Numerics;
using System.Text;

namespace MC3DE.Formats.Ps2;

/// <summary>
/// PS2 memory-card `icon.sys` (964 bytes, psx2icon.md). The game builds its own at save time (template
/// 0x70F460, setters FUN_002357B8 / 00235818 / 00235880 / 002358A8, values from FUN_001AE1C8); see
/// <see cref="Game"/>. The disc's `psx2icon/icon.sys` is a leftover (title "Midnight Club 2", half-scale
/// background colours) that the game never reads.
/// </summary>
public sealed class Ps2IconSys
{
    /// <summary>Byte offset of the title's second line (title bytes are 2-byte Shift-JIS).</summary>
    public ushort LineBreak;
    public uint BackgroundAlpha;
    /// <summary>Corner colours (top-left, top-right, bottom-left, bottom-right), 0..255.</summary>
    public (int R, int G, int B)[] Background = new (int, int, int)[4];
    public Vector3[] LightDirections = new Vector3[3];
    public Vector3[] LightColours = new Vector3[3];
    public Vector3 Ambient;
    /// <summary>Raw Shift-JIS title (68 bytes max).</summary>
    public byte[] Title = [];
    /// <summary>List, copy and delete icon file names.</summary>
    public string[] IconFiles = ["", "", ""];

    public static Ps2IconSys Read(byte[] d)
    {
        if (d.Length < 964 || Encoding.ASCII.GetString(d, 0, 4) != "PS2D") throw new InvalidDataException("not an icon.sys");
        int I(int o) => BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(o));
        float F(int o) => BinaryPrimitives.ReadSingleLittleEndian(d.AsSpan(o));
        Vector3 V(int o) => new(F(o), F(o + 4), F(o + 8));
        string Z(int o, int n) { int e = Array.IndexOf(d, (byte)0, o, n); return Encoding.ASCII.GetString(d, o, (e < 0 ? o + n : e) - o); }
        var s = new Ps2IconSys
        {
            LineBreak = BinaryPrimitives.ReadUInt16LittleEndian(d.AsSpan(6)),
            BackgroundAlpha = (uint)I(0x0C),
            Ambient = V(0xB0),
        };
        for (int i = 0; i < 4; i++) s.Background[i] = (I(0x10 + 16 * i), I(0x14 + 16 * i), I(0x18 + 16 * i));
        for (int i = 0; i < 3; i++) { s.LightDirections[i] = V(0x50 + 16 * i); s.LightColours[i] = V(0x80 + 16 * i); }
        int t = Array.IndexOf(d, (byte)0, 0xC0, 68);
        s.Title = d[0xC0..(t < 0 ? 0x104 : t)];
        for (int i = 0; i < 3; i++) s.IconFiles[i] = Z(0x104 + 64 * i, 64);
        return s;
    }

    /// <summary>The values FUN_001AE1C8 sets (colours ×255 truncated by cvt.w.s, e.g. 0.180392 × 255 = 45.99996 → 45; alpha 0.9 × 128); all three icons are
    /// `iconview.ico`, copied from `psx2icon/iconview.psi`. The title is set separately: "Midnight Club III" at
    /// boot, then "MC3 Remix %d%%\n%s" (completion, profile name) on save, widened to full-width Shift-JIS with
    /// the line break at the '\n'.</summary>
    public static Ps2IconSys Game() => new()
    {
        BackgroundAlpha = 115,
        Background = [(0, 40, 45), (0, 73, 84), (0, 22, 24), (0, 40, 45)],
        LightDirections = [new(-0.65f, 0.35f, 0.67f), new(0.35f, 0.61f, 0.71f), new(0.1f, 0.1f, 0.98f)],
        LightColours = [Vector3.Zero, Vector3.Zero, new(0.4f)],
        Ambient = new(0.1f),
        IconFiles = ["iconview.ico", "iconview.ico", "iconview.ico"],
    };
}

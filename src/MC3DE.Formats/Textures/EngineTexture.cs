using System.Buffers.Binary;
using MC3DE.Formats.Ps2;

namespace MC3DE.Formats.Textures;

/// <summary>
/// The engine's texture object (FUN_0052C838) inside a memory image: TEX0 at +0x40, the CLUT record at +0x90 (its
/// entries from +0x10), the image record at +0x94 (+0x08 the first level's texels; u16 +0x30 = 0x0101 when the texels
/// were stored for an upload as PSMCT32, i.e. swizzled, else the native format code with linear texels). The CLUT is
/// CSM1-ordered for PSMT8 and 16 linear entries for PSMT4. Used by the Flash bitmaps (flash.md) and the props pack's
/// breakable-window texture (city.md "Breakable windows").
/// </summary>
public static class EngineTexture
{
    /// <summary>Reads <paramref name="length"/> bytes of the image at <paramref name="address"/>.</summary>
    public delegate ReadOnlySpan<byte> Reader(uint address, int length);

    /// <summary>Decodes the texture object at <paramref name="tex"/> to RGBA8 (alpha 0x80 = 255); the texels at
    /// <paramref name="texels"/> when non-zero, else the image record's.</summary>
    public static (Tex0 Tex0, byte[] Rgba) Decode(Reader read, uint tex, uint texels = 0)
    {
        uint U32(uint a) => BinaryPrimitives.ReadUInt32LittleEndian(read(a, 4));
        var tex0 = new Tex0(BinaryPrimitives.ReadUInt64LittleEndian(read(tex + 0x40, 8)));
        int w = tex0.Width, h = tex0.Height;
        uint image = U32(tex + 0x94);
        if (texels == 0) texels = U32(image + 8);
        bool swizzled = BinaryPrimitives.ReadUInt16LittleEndian(read(image + 0x30, 2)) == 0x0101;
        uint clut = U32(tex + 0x90) + 0x10;
        var rgba = new byte[w * h * 4];
        switch (tex0.Psm)
        {
            case Psm.T8:
            {
                var idx = swizzled ? Gs.UnswizzleT8(read(texels, w * h), w, h) : read(texels, w * h).ToArray();
                var pal = read(clut, 1024);
                for (int i = 0; i < w * h; i++) Put(rgba, i, pal, Gs.Csm1(idx[i]) * 4);
                break;
            }
            case Psm.T4:
            {
                var pal = read(clut, 64);
                if (swizzled)
                {
                    var idx = Gs.UnswizzleT4(read(texels, w * h / 2), w, h);
                    for (int i = 0; i < w * h; i++) Put(rgba, i, pal, idx[i] * 4);
                }
                else
                {
                    var src = read(texels, w * h / 2);
                    for (int i = 0; i < w * h; i++) Put(rgba, i, pal, ((src[i >> 1] >> ((i & 1) * 4)) & 0xF) * 4);
                }
                break;
            }
            default:
                throw new NotSupportedException($"texture format {tex0.Psm}");
        }
        return (tex0, rgba);
    }

    /// <summary>
    /// The breakable window's texture in a props library (city.md "Breakable windows"): the first prop type placed in
    /// the library's 29 class lists (count +0x10 + 4k, pointer array +0x84 + 4k from the root at 0x80) whose window
    /// definition +0x60 is set, its texture object at definition +0x30 (`a_prop_window`, embedded in the pack).
    /// Null when no placed type has a window.
    /// </summary>
    public static (Tex0 Tex0, byte[] Rgba)? PropWindow(byte[] pack)
    {
        if (pack.Length < 0x100) return null;
        uint baseAddr = BinaryPrimitives.ReadUInt32LittleEndian(pack);
        ReadOnlySpan<byte> Read(uint a, int n)
        {
            long o = (long)a - baseAddr + 0x80;
            if (o < 0x80 || o + n > pack.Length) throw new InvalidDataException($"pointer 0x{a:x} outside the pack");
            return pack.AsSpan((int)o, n);
        }
        uint U32(uint a) => BinaryPrimitives.ReadUInt32LittleEndian(Read(a, 4));
        uint root = baseAddr;
        for (uint k = 0; k < 29; k++)
        {
            int count = (int)U32(root + 0x10 + 4 * k);
            uint array = U32(root + 0x84 + 4 * k);
            if (count <= 0 || array == 0) continue;
            for (uint i = 0; i < count; i++)
            {
                uint type = U32(U32(array + 4 * i) + 0x0C);
                if (type == 0) continue;
                uint window = U32(type + 0x60);
                if (window == 0) continue;
                return Decode(Read, U32(window + 0x30));
            }
        }
        return null;
    }

    private static void Put(byte[] rgba, int i, ReadOnlySpan<byte> pal, int c)
    {
        rgba[i * 4] = pal[c]; rgba[i * 4 + 1] = pal[c + 1]; rgba[i * 4 + 2] = pal[c + 2];
        rgba[i * 4 + 3] = Gs.Alpha(pal[c + 3]);
    }
}

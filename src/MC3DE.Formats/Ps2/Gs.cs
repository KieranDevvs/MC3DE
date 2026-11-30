namespace MC3DE.Formats.Ps2;

/// <summary>GS pixel storage formats (TEX0.PSM).</summary>
public enum Psm
{
    Ct32 = 0x00, Ct24 = 0x01, Ct16 = 0x02, Ct16S = 0x0A,
    T8 = 0x13, T4 = 0x14, T8H = 0x1B, T4HL = 0x24, T4HH = 0x2C,
}

/// <summary>Decoded GS TEX0 register (texture base, size, format, CLUT settings).</summary>
public readonly record struct Tex0(ulong Raw)
{
    public int Tbp0 => (int)(Raw & 0x3FFF);
    public int Tbw => (int)((Raw >> 14) & 0x3F);
    public Psm Psm => (Psm)((Raw >> 20) & 0x3F);
    public int Width => 1 << (int)((Raw >> 26) & 0xF);
    public int Height => 1 << (int)((Raw >> 30) & 0xF);
    public bool HasAlpha => ((Raw >> 34) & 1) != 0;
    public int Cbp => (int)((Raw >> 37) & 0x3FFF);
    public int Cpsm => (int)((Raw >> 51) & 0xF);
    public int Csm => (int)((Raw >> 55) & 1);

    /// <summary>Bits per pixel of the texel data.</summary>
    public int Bpp => Psm switch { Psm.T4 or Psm.T4HL or Psm.T4HH => 4, Psm.T8 or Psm.T8H => 8, Psm.Ct16 or Psm.Ct16S => 16, Psm.Ct24 => 24, _ => 32 };

    public override string ToString() => $"{Width}x{Height} {Psm} tbw {Tbw}{(HasAlpha ? " rgba" : " rgb")}";
}

/// <summary>Conversions between PS2 GS memory layouts and linear images.</summary>
public static class Gs
{
    /// <summary>
    /// Unswizzles PSMT8 indices that were uploaded as PSMCT32 (a common PS2 trick for faster transfers):
    /// the bytes are in GS column/block order. Standard algorithm used by PS2 texture tools.
    /// </summary>
    public static byte[] UnswizzleT8(ReadOnlySpan<byte> src, int w, int h)
    {
        var dst = new byte[w * h];
        for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++)
        {
            int block = (y & ~0xF) * w + (x & ~0xF) * 2;
            int swap = (((y + 2) >> 2) & 1) * 4;
            int posY = (((y & ~3) >> 1) + (y & 1)) & 7;
            int column = posY * w * 2 + ((x + swap) & 7) * 4;
            int b = ((y >> 1) & 1) + ((x >> 2) & 2);
            int s = block + column + b;
            dst[y * w + x] = s < src.Length ? src[s] : (byte)0;
        }
        return dst;
    }

    /// <summary>
    /// Unswizzles PSMT4 indices that were uploaded as PSMCT32 (page/block/column order), returning one index
    /// per byte. Standard algorithm used by PS2 texture tools.
    /// </summary>
    public static byte[] UnswizzleT4(ReadOnlySpan<byte> src, int w, int h)
    {
        var dst = new byte[w * h];
        int pagesHorz = (w + 127) / 128, pagesVert = (h + 127) / 128;
        for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++)
        {
            int pageX = x & ~0x7F, pageY = y & ~0x7F;
            int pageNumber = (pageY / 128) * pagesHorz + (pageX / 128);
            int page32Y = (pageNumber / pagesVert) * 32;
            int page32X = (pageNumber % pagesVert) * 64;
            int pageLocation = page32Y * h * 2 + page32X * 4;
            int locX = x & 0x7F, locY = y & 0x7F;
            int blockLocation = ((locX & ~0x1F) >> 1) * h + (locY & ~0xF) * 2;
            int swap = (((locY + 2) >> 2) & 1) * 4;
            int posY = (((locY & ~3) >> 1) + (locY & 1)) & 7;
            int columnLocation = posY * h * 2 + ((locX + swap) & 7) * 4;
            int byteNum = (locX >> 3) & 3;
            bool high = ((locY >> 1) & 1) != 0;
            int p = pageLocation + blockLocation + columnLocation + byteNum;
            byte b = p < src.Length ? src[p] : (byte)0;
            dst[y * w + x] = (byte)(high ? b >> 4 : b & 0xF);
        }
        return dst;
    }

    /// <summary>CSM1 CLUT entry order for 256-colour palettes: entries 8-15 and 16-23 of every 32 are swapped.</summary>
    public static int Csm1(int i) => (i & ~0x18) | ((i & 8) << 1) | ((i & 16) >> 1);

    /// <summary>PS2 alpha (0..0x80 = 0..1) to 8-bit.</summary>
    public static byte Alpha(byte a) => (byte)Math.Min(255, a * 2);
}

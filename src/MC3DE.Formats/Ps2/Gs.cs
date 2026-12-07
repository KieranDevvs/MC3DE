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
        for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++)
        {
            int n = StreamNibbleT4(x, y, w, h);
            int p = n >> 1;
            byte b = p < src.Length ? src[p] : (byte)0;
            dst[y * w + x] = (byte)((n & 1) != 0 ? b >> 4 : b & 0xF);
        }
        return dst;
    }

    /// <summary>The nibble of the host stream (byte · 2 + high) holding PSMT4 pixel (x, y) of a <paramref name="w"/> ×
    /// <paramref name="h"/> texture uploaded as PSMCT32 (<see cref="UnswizzleT4"/>).</summary>
    private static int StreamNibbleT4(int x, int y, int w, int h)
    {
        int pagesHorz = (w + 127) / 128, pagesVert = (h + 127) / 128;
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
        return (pageLocation + blockLocation + columnLocation + byteNum) * 2 + (high ? 1 : 0);
    }

    // GS local-memory layouts (GS User's Manual, "Local memory"): a page is 8 KB (32 blocks of 256 bytes); PSMCT32 pages
    // are 64 × 32 pixels of 8 × 8-pixel blocks, PSMT8 pages 128 × 64 of 16 × 16, PSMT4 pages 128 × 128 of 32 × 16.
    private static readonly int[,] Block32 = { { 0, 1, 4, 5, 16, 17, 20, 21 }, { 2, 3, 6, 7, 18, 19, 22, 23 }, { 8, 9, 12, 13, 24, 25, 28, 29 }, { 10, 11, 14, 15, 26, 27, 30, 31 } };
    private static readonly int[,] Column32 =
    {
        { 0, 1, 4, 5, 8, 9, 12, 13 }, { 2, 3, 6, 7, 10, 11, 14, 15 }, { 16, 17, 20, 21, 24, 25, 28, 29 }, { 18, 19, 22, 23, 26, 27, 30, 31 },
        { 32, 33, 36, 37, 40, 41, 44, 45 }, { 34, 35, 38, 39, 42, 43, 46, 47 }, { 48, 49, 52, 53, 56, 57, 60, 61 }, { 50, 51, 54, 55, 58, 59, 62, 63 },
    };
    private static readonly int[,] Block4 = { { 0, 2, 8, 10 }, { 1, 3, 9, 11 }, { 4, 6, 12, 14 }, { 5, 7, 13, 15 }, { 16, 18, 24, 26 }, { 17, 19, 25, 27 }, { 20, 22, 28, 30 }, { 21, 23, 29, 31 } };

    /// <summary>Byte address of a PSMCT32 pixel's word (base block <paramref name="bp"/>, buffer width <paramref name="bw"/> × 64).</summary>
    public static int AddressCt32(int x, int y, int bp, int bw)
    {
        int block = bp + ((y >> 5) * bw + (x >> 6)) * 32 + Block32[(y >> 3) & 3, (x >> 3) & 7];
        return block * 256 + Column32[y & 7, x & 7] * 4;
    }

    /// <summary>Nibble address of a PSMT4 pixel (PSMT4 pages are 128 × 128, so a row of pages is <paramref name="bw"/> / 2).</summary>
    public static int AddressT4(int x, int y, int bp, int bw)
    {
        int page = (y >> 7) * (bw >> 1) + (x >> 7);
        return (bp * 256 + page * 8192) * 2 + T4Page.Value[(y & 127) * 128 + (x & 127)];
    }

    /// <summary>The nibble offset of each PSMT4 pixel in its page, derived from data rather than tabulated by hand: one
    /// 128 × 128 PSMT4 page uploaded as a 64 × 32 PSMCT32 image (buffer width 1, as the city upload does) puts host
    /// nibble n at the PSMCT32 address of its word, and <see cref="UnswizzleT4"/> (exact on every city level 0) says
    /// which host nibble pixel (x, y) reads.</summary>
    private static readonly Lazy<int[]> T4Page = new(() =>
    {
        var t = new int[128 * 128];
        for (int y = 0; y < 128; y++)
        for (int x = 0; x < 128; x++)
        {
            int n = StreamNibbleT4(x, y, 128, 128);
            int word = (n >> 1) >> 2;
            int a = AddressCt32(word % 64, word / 64, 0, 1) + ((n >> 1) & 3);
            t[y * 128 + x] = a * 2 + (n & 1);
        }
        return t;
    });

    /// <summary>
    /// The PSMT4 indices (one per byte) of a <paramref name="w"/> × <paramref name="h"/> texture read at block 0 with
    /// buffer width <paramref name="tbw"/>, after the host data was written at block 0 as an
    /// <paramref name="uploadW"/> × <paramref name="uploadH"/> image in <paramref name="uploadPsm"/> (PSMCT32 or PSMT4)
    /// with buffer width ⌈uploadW / 64⌉, as the city texture upload FUN_002B7ED8 does.
    /// </summary>
    public static byte[] ReadT4AfterUpload(ReadOnlySpan<byte> src, int uploadW, int uploadH, Psm uploadPsm, int w, int h, int tbw)
    {
        int dbw = Math.Max(1, (uploadW + 63) >> 6);
        var mem = new byte[Math.Max(2, (Math.Max(w, uploadW) + 127) / 128) * Math.Max(1, (Math.Max(h, uploadH) + 127) / 128) * 8192 * 4];
        if (uploadPsm == Psm.Ct32)
        {
            for (int y = 0, i = 0; y < uploadH; y++)
            for (int x = 0; x < uploadW; x++, i += 4)
            {
                int a = AddressCt32(x, y, 0, dbw);
                for (int b = 0; b < 4; b++) mem[a + b] = i + b < src.Length ? src[i + b] : (byte)0;
            }
        }
        else if (uploadPsm == Psm.T4)
        {
            for (int y = 0, i = 0; y < uploadH; y++)
            for (int x = 0; x < uploadW; x++, i++)
            {
                int v = (i >> 1) < src.Length ? (src[i >> 1] >> ((i & 1) * 4)) & 0xF : 0;
                int n = AddressT4(x, y, 0, dbw);
                mem[n >> 1] = (byte)((n & 1) != 0 ? (mem[n >> 1] & 0x0F) | (v << 4) : (mem[n >> 1] & 0xF0) | v);
            }
        }
        else throw new NotSupportedException($"Upload format {uploadPsm} for PSMT4 not supported.");
        var dst = new byte[w * h];
        for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++)
        {
            int n = AddressT4(x, y, 0, tbw);
            dst[y * w + x] = (byte)((mem[n >> 1] >> ((n & 1) * 4)) & 0xF);
        }
        return dst;
    }

    /// <summary>CSM1 CLUT entry order for 256-colour palettes: entries 8-15 and 16-23 of every 32 are swapped.</summary>
    public static int Csm1(int i) => (i & ~0x18) | ((i & 8) << 1) | ((i & 16) >> 1);

    /// <summary>PS2 alpha (0..0x80 = 0..1) to 8-bit.</summary>
    public static byte Alpha(byte a) => (byte)Math.Min(255, a * 2);
}

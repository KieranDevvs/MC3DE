namespace MC3DE.Formats.Imaging;

/// <summary>
/// PS2 IPU still images (<c>texture/*.ipu</c>: loading and legal screens), decoded as the game's loader
/// FUN_005261A8 has the IPU do it (docs/formats/movies.md):
/// <code>
/// char[4] "ipum", u32 size, u16 width, u16 height, u32 frames (1), then the bitstream (MSB first).
/// The first 8 bits are flags for IPU_CTRL (bits 0-1 intra DC precision, 2 DTD, 4 alternate scan, 5 intra VLC format,
/// 6 q-scale type, 7 MPEG-1); then one IDEC run: per macroblock (no address increment before the first, else '1'),
/// macroblock_type '1' intra / '01' intra + 5-bit quantiser_scale_code, 6 blocks (4 Y, Cb, Cr) of MPEG-2 intra
/// coefficients (DC size tables B.12 / B.13, AC table B.14, MPEG-2 escape), dequantised with the default intra
/// matrix (the libipu table at 0x61FAC0) and q-scale 2·code (IDEC starts with code 1), mismatch control, IDCT, and
/// the IPU's BT.601 colour conversion to RGB.
/// </code>
/// The images come out upright in macroblock order; the game flips them only because its textures are stored
/// bottom-up.
/// </summary>
public static class Ipu
{
    /// <summary>Decodes an .ipu file to (width, height, RGBA8 rows top to bottom).</summary>
    public static (int Width, int Height, byte[] Rgba) Decode(byte[] file)
    {
        if (file.Length < 16 || file[0] != 'i' || file[1] != 'p' || file[2] != 'u' || file[3] != 'm')
            throw new InvalidDataException("Not an ipum file.");
        int w = BitConverter.ToUInt16(file, 8), h = BitConverter.ToUInt16(file, 10);
        var bs = new BitReader(file, 16);
        int flags = bs.Get(8);
        int idp = flags & 3;
        bool dtd = (flags & 4) != 0, alt = (flags & 0x10) != 0, ivf = (flags & 0x20) != 0, qst = (flags & 0x40) != 0, mp1 = (flags & 0x80) != 0;
        if (dtd || alt || ivf || qst || mp1) throw new NotSupportedException($"IPU flags 0x{flags:X2} not supported.");
        var rgba = new byte[w * h * 4];
        int mbw = w / 16, mbh = h / 16;
        int qcode = 1;
        var pred = new int[3];
        var blocks = new int[6][];
        for (int i = 0; i < 6; i++) blocks[i] = new int[64];
        var f = new int[64];
        for (int mb = 0; mb < mbw * mbh; mb++)
        {
            if (mb > 0 && bs.Bit() != 1) throw new InvalidDataException("Unsupported macroblock address increment.");
            if (bs.Bit() == 0)
            {
                if (bs.Bit() != 1) throw new InvalidDataException("Bad macroblock type.");
                qcode = bs.Get(5);
            }
            if (mb == 0) pred[0] = pred[1] = pred[2] = 128 << idp;
            int qs = 2 * qcode;
            for (int b = 0; b < 6; b++)
            {
                int cc = b < 4 ? 0 : b - 3;
                int size = cc == 0 ? bs.Vlc(DcLuma) : bs.Vlc(DcChroma);
                int diff = 0;
                if (size > 0)
                {
                    int v = bs.Get(size);
                    diff = v >= 1 << (size - 1) ? v : v - ((1 << size) - 1);
                }
                pred[cc] += diff;
                Array.Clear(f);
                f[0] = Math.Clamp(pred[cc] * (8 >> idp), -2048, 2047);
                int i = 0;
                while (true)
                {
                    int code = bs.Vlc(Ac);
                    if (code == Eob) break;
                    int run, lev;
                    if (code == Esc)
                    {
                        run = bs.Get(6);
                        lev = bs.Get(12);
                        if (lev >= 2048) lev -= 4096;
                    }
                    else
                    {
                        run = code >> 8;
                        lev = code & 0xFF;
                        if (bs.Bit() == 1) lev = -lev;
                    }
                    i += run + 1;
                    if (i > 63) throw new InvalidDataException("Coefficient index overflow.");
                    int k = ZigZag[i];
                    int mag = 2 * Math.Abs(lev) * Matrix[k] * qs / 32;
                    f[k] = Math.Clamp(lev < 0 ? -mag : mag, -2048, 2047);
                }
                int sum = 0;
                foreach (int c in f) sum += c;
                if ((sum & 1) == 0) f[63] ^= 1;
                Idct(f, blocks[b]);
            }
            int mx = mb % mbw * 16, my = mb / mbw * 16;
            for (int y = 0; y < 16; y++)
                for (int x = 0; x < 16; x++)
                {
                    int yy = blocks[(y >> 3) * 2 + (x >> 3)][(y & 7) * 8 + (x & 7)];
                    int ci = (y >> 1) * 8 + (x >> 1);
                    double cb = blocks[4][ci] - 128, cr = blocks[5][ci] - 128, lum = (yy - 16) * 1.164;
                    int o = ((my + y) * w + mx + x) * 4;
                    rgba[o] = Clip(lum + 1.596 * cr);
                    rgba[o + 1] = Clip(lum - 0.813 * cr - 0.391 * cb);
                    rgba[o + 2] = Clip(lum + 2.018 * cb);
                    rgba[o + 3] = 255;
                }
        }
        return (w, h, rgba);
    }

    private static byte Clip(double v) => (byte)Math.Clamp((int)(v + 0.5), 0, 255);

    private static readonly double[,] Cos = BuildCos();

    private static double[,] BuildCos()
    {
        var c = new double[8, 8];
        for (int u = 0; u < 8; u++)
            for (int x = 0; x < 8; x++)
                c[u, x] = (u == 0 ? Math.Sqrt(0.125) : 0.5) * Math.Cos((2 * x + 1) * u * Math.PI / 16);
        return c;
    }

    private static void Idct(int[] f, int[] outp)
    {
        Span<double> tmp = stackalloc double[64];
        for (int v = 0; v < 8; v++)
            for (int x = 0; x < 8; x++)
            {
                double s = 0;
                for (int u = 0; u < 8; u++) s += Cos[u, x] * f[v * 8 + u];
                tmp[v * 8 + x] = s;
            }
        for (int x = 0; x < 8; x++)
            for (int y = 0; y < 8; y++)
            {
                double s = 0;
                for (int v = 0; v < 8; v++) s += Cos[v, y] * tmp[v * 8 + x];
                outp[y * 8 + x] = Math.Clamp((int)Math.Floor(s + 0.5), 0, 255);
            }
    }

    private static readonly int[] ZigZag =
    [
        0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28,
        35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
    ];

    /// <summary>Default MPEG intra quantiser matrix in raster order (the libipu table holds it in zigzag order).</summary>
    private static readonly int[] Matrix = BuildMatrix();

    private static int[] BuildMatrix()
    {
        int[] zz =
        [
            8, 16, 16, 19, 16, 19, 22, 22, 22, 22, 22, 22, 26, 24, 26, 27, 27, 27, 26, 26, 26, 26, 27, 27, 27, 29, 29, 29, 34, 34, 34, 29,
            29, 29, 27, 27, 29, 29, 32, 32, 34, 34, 37, 38, 37, 35, 35, 34, 35, 38, 38, 40, 40, 40, 48, 48, 46, 46, 56, 56, 58, 69, 69, 83,
        ];
        var m = new int[64];
        for (int i = 0; i < 64; i++) m[ZigZag[i]] = zz[i];
        return m;
    }

    private const int Eob = -1, Esc = -2;

    private static Dictionary<(int Len, int Code), int> Table(params (string Bits, int Value)[] entries) =>
        entries.ToDictionary(e => (e.Bits.Length, Convert.ToInt32(e.Bits, 2)), e => e.Value);

    private static readonly Dictionary<(int, int), int> DcLuma = Table(
        ("100", 0), ("00", 1), ("01", 2), ("101", 3), ("110", 4), ("1110", 5), ("11110", 6), ("111110", 7),
        ("1111110", 8), ("11111110", 9), ("111111110", 10), ("111111111", 11));

    private static readonly Dictionary<(int, int), int> DcChroma = Table(
        ("00", 0), ("01", 1), ("10", 2), ("110", 3), ("1110", 4), ("11110", 5), ("111110", 6), ("1111110", 7),
        ("11111110", 8), ("111111110", 9), ("1111111110", 10), ("1111111111", 11));

    private static int R(int run, int level) => run << 8 | level;

    /// <summary>ISO 13818-2 table B.14 (run &lt;&lt; 8 | level; the sign bit follows the code).</summary>
    private static readonly Dictionary<(int, int), int> Ac = Table(
        ("10", Eob), ("000001", Esc),
        ("11", R(0, 1)), ("011", R(1, 1)), ("0100", R(0, 2)), ("0101", R(2, 1)), ("00101", R(0, 3)), ("00111", R(3, 1)),
        ("00110", R(4, 1)), ("000110", R(1, 2)), ("000111", R(5, 1)), ("000101", R(6, 1)), ("000100", R(7, 1)),
        ("0000110", R(0, 4)), ("0000100", R(2, 2)), ("0000111", R(8, 1)), ("0000101", R(9, 1)),
        ("00100110", R(0, 5)), ("00100001", R(0, 6)), ("00100101", R(1, 3)), ("00100100", R(3, 2)),
        ("00100111", R(10, 1)), ("00100011", R(11, 1)), ("00100010", R(12, 1)), ("00100000", R(13, 1)),
        ("0000001010", R(0, 7)), ("0000001100", R(1, 4)), ("0000001011", R(2, 3)), ("0000001111", R(4, 2)),
        ("0000001001", R(5, 2)), ("0000001110", R(14, 1)), ("0000001101", R(15, 1)), ("0000001000", R(16, 1)),
        ("000000011101", R(0, 8)), ("000000011000", R(0, 9)), ("000000010011", R(0, 10)), ("000000010000", R(0, 11)),
        ("000000011011", R(1, 5)), ("000000010100", R(2, 4)), ("000000011100", R(3, 3)), ("000000010010", R(4, 3)),
        ("000000011110", R(6, 2)), ("000000010101", R(7, 2)), ("000000010001", R(8, 2)), ("000000011111", R(17, 1)),
        ("000000011010", R(18, 1)), ("000000011001", R(19, 1)), ("000000010111", R(20, 1)), ("000000010110", R(21, 1)),
        ("0000000011010", R(0, 12)), ("0000000011001", R(0, 13)), ("0000000011000", R(0, 14)), ("0000000010111", R(0, 15)),
        ("0000000010110", R(1, 6)), ("0000000010101", R(1, 7)), ("0000000010100", R(2, 5)), ("0000000010011", R(3, 4)),
        ("0000000010010", R(5, 3)), ("0000000010001", R(9, 2)), ("0000000010000", R(10, 2)), ("0000000011111", R(22, 1)),
        ("0000000011110", R(23, 1)), ("0000000011101", R(24, 1)), ("0000000011100", R(25, 1)), ("0000000011011", R(26, 1)),
        ("00000000011111", R(0, 16)), ("00000000011110", R(0, 17)), ("00000000011101", R(0, 18)), ("00000000011100", R(0, 19)),
        ("00000000011011", R(0, 20)), ("00000000011010", R(0, 21)), ("00000000011001", R(0, 22)), ("00000000011000", R(0, 23)),
        ("00000000010111", R(0, 24)), ("00000000010110", R(0, 25)), ("00000000010101", R(0, 26)), ("00000000010100", R(0, 27)),
        ("00000000010011", R(0, 28)), ("00000000010010", R(0, 29)), ("00000000010001", R(0, 30)), ("00000000010000", R(0, 31)),
        ("000000000011000", R(0, 32)), ("000000000010111", R(0, 33)), ("000000000010110", R(0, 34)), ("000000000010101", R(0, 35)),
        ("000000000010100", R(0, 36)), ("000000000010011", R(0, 37)), ("000000000010010", R(0, 38)), ("000000000010001", R(0, 39)),
        ("000000000010000", R(0, 40)), ("000000000011111", R(1, 8)), ("000000000011110", R(1, 9)), ("000000000011101", R(1, 10)),
        ("000000000011100", R(1, 11)), ("000000000011011", R(1, 12)), ("000000000011010", R(1, 13)), ("000000000011001", R(1, 14)),
        ("0000000000010011", R(1, 15)), ("0000000000010010", R(1, 16)), ("0000000000010001", R(1, 17)), ("0000000000010000", R(1, 18)),
        ("0000000000010100", R(6, 3)), ("0000000000011010", R(11, 2)), ("0000000000011001", R(12, 2)), ("0000000000011000", R(13, 2)),
        ("0000000000010111", R(14, 2)), ("0000000000010110", R(15, 2)), ("0000000000010101", R(16, 2)), ("0000000000011111", R(27, 1)),
        ("0000000000011110", R(28, 1)), ("0000000000011101", R(29, 1)), ("0000000000011100", R(30, 1)), ("0000000000011011", R(31, 1)));

    private sealed class BitReader(byte[] data, int start)
    {
        private long _pos = (long)start * 8;

        public int Bit()
        {
            long byteIndex = _pos >> 3;
            if (byteIndex >= data.Length) throw new InvalidDataException("IPU stream ended early.");
            int b = data[byteIndex] >> (7 - (int)(_pos & 7)) & 1;
            _pos++;
            return b;
        }

        public int Get(int n)
        {
            int v = 0;
            for (int i = 0; i < n; i++) v = v << 1 | Bit();
            return v;
        }

        public int Vlc(Dictionary<(int, int), int> table)
        {
            int code = 0;
            for (int len = 1; len <= 17; len++)
            {
                code = code << 1 | Bit();
                if (table.TryGetValue((len, code), out int value)) return value;
            }
            throw new InvalidDataException("Bad IPU variable-length code.");
        }
    }
}

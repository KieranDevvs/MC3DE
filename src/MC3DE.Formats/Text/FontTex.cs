using System.Buffers.Binary;

namespace MC3DE.Formats.Text;

/// <summary>One glyph: its character, the rectangle in its texture page, and two signed offsets.</summary>
/// <param name="OffsetA">i8 at +8 (e.g. −14 for most arial12 glyphs: the top relative to the baseline, inferred).</param>
/// <param name="OffsetB">i8 at +9 (e.g. −3; meaning not traced).</param>
public readonly record struct Glyph(int Char, int Page, byte X, byte Y, byte Width, byte Height, sbyte OffsetA, sbyte OffsetB);

/// <summary>
/// Bitmap fonts (<c>fonts/*.fonttex</c>, 24 files) with texture pages <c>fonts/texture/&lt;font&gt;_NN.tex</c> (and
/// <c>_NNs.tex</c> companions).
/// <code>
/// f32 1.02, u32 header[10]                     header[0] e.g. 16 for arial12 (size), the rest not traced
/// u32 glyphCount (+0x2C)
/// glyphCount x { u32 char, u8 x, u8 y, u8 w, u8 h, i8 a, i8 b }      (10 bytes, sorted by char)
/// u32 pageCount, u32 pageEnd[pageCount]       cumulative glyph counts: glyphs [pageEnd[k-1], pageEnd[k]) are on page k
/// </code>
/// Every one of the 24 fonts parses to exactly its file size.
/// </summary>
public sealed record FontTex(float Version, uint[] Header, IReadOnlyList<Glyph> Glyphs, int PageCount)
{
    public static FontTex Read(byte[] d)
    {
        uint U(int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
        float version = BitConverter.ToSingle(d, 0);
        var header = Enumerable.Range(0, 10).Select(i => U(4 + 4 * i)).ToArray();
        int n = (int)U(0x2C);
        int end = 0x30 + 10 * n;
        if (end + 4 > d.Length) throw new InvalidDataException("Not a font.");
        int pages = (int)U(end);
        if (end + 4 + 4 * pages != d.Length) throw new InvalidDataException("Font size mismatch.");
        var pageEnds = Enumerable.Range(0, pages).Select(k => (int)U(end + 4 + 4 * k)).ToArray();
        var glyphs = new Glyph[n];
        for (int i = 0; i < n; i++)
        {
            int o = 0x30 + 10 * i;
            int page = Array.FindIndex(pageEnds, e => i < e);
            glyphs[i] = new Glyph((int)U(o), page, d[o + 4], d[o + 5], d[o + 6], d[o + 7], (sbyte)d[o + 8], (sbyte)d[o + 9]);
        }
        return new FontTex(version, header, glyphs, pages);
    }
}

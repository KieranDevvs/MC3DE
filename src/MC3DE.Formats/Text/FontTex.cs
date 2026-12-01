using System.Buffers.Binary;

namespace MC3DE.Formats.Text;

/// <summary>One glyph: its character, the rectangle in its texture page, its vertical offset and advance adjustment.</summary>
/// <param name="OffsetY">i8: added to the line's y (with the font's BaselineOffset) to place the glyph (FUN_002BCxxx draw).</param>
/// <param name="AdvanceAdjust">i8: the pen advances by Width + AdvanceAdjust + the font's Spacing.</param>
public readonly record struct Glyph(int Char, int Page, byte X, byte Y, byte Width, byte Height, sbyte OffsetY, sbyte AdvanceAdjust);

/// <summary>
/// Bitmap fonts (<c>fonts/*.fonttex</c>, 24 files) with texture pages <c>fonts/texture/&lt;font&gt;_NN.tex</c> (and
/// <c>_NNs.tex</c> companions).
/// <code>
/// f32 version (1.02), then (loader FUN_002BC048 → font +0x28..+0x4C; meanings from the draw at 0x2BCxxx):
///   [0] line height (a newline adds it)     [1] spacing added to every advance   [2] space width (a backspace backs up a
///   quarter of it)  [3] fixed cell width for monospaced drawing (glyphs centred in it; = 2·[2] before v1.01)
///   [4] baseline offset added to glyph y    [5] extra height counted in a block's height
///   [6..9] outline/shadow margins: when any is non-zero the "_NNs" pages are loaded (v ≥ 1.02 for [4..9])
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

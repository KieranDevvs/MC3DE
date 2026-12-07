using System.Buffers.Binary;
using MC3DE.Formats.Archives;
using MC3DE.Formats.Imaging;
using MC3DE.Formats.Textures;

namespace MC3DE.Formats.Tests;

public class TextureTests
{
    private static byte[] Build(int w, int h, TexFormat format, int mips, byte[] palette, params byte[][] levels)
    {
        var header = new byte[14];
        BinaryPrimitives.WriteUInt16LittleEndian(header, (ushort)w);
        BinaryPrimitives.WriteUInt16LittleEndian(header.AsSpan(2), (ushort)h);
        BinaryPrimitives.WriteUInt16LittleEndian(header.AsSpan(4), (ushort)format);
        BinaryPrimitives.WriteUInt16LittleEndian(header.AsSpan(6), (ushort)mips);
        return [.. header, .. palette, .. levels.SelectMany(l => l)];
    }

    // .tex palettes are stored BGRA.
    private static byte[] Palette(int entries, Func<int, (byte R, byte G, byte B, byte A)> colour) =>
        [.. Enumerable.Range(0, entries).SelectMany(i => { var c = colour(i); return new[] { c.B, c.G, c.R, c.A }; })];

    [Fact]
    public void P4_reads_low_nibble_first()
    {
        var pal = Palette(16, i => ((byte)(i * 10), 0, 0, 255));
        var tex = Texture.Read(Build(2, 1, TexFormat.P4, 1, pal, [0x21]));
        var rgba = tex.ToRgba();
        Assert.Equal(10, rgba[0]); // pixel 0 = index 1
        Assert.Equal(20, rgba[4]); // pixel 1 = index 2
    }

    [Fact]
    public void Opaque_formats_ignore_palette_alpha_and_alpha_formats_keep_it()
    {
        var pal = Palette(256, _ => (1, 2, 3, 40));
        Assert.Equal(255, Texture.Read(Build(1, 1, TexFormat.P8, 1, pal, [0])).ToRgba()[3]);
        Assert.Equal(40, Texture.Read(Build(1, 1, TexFormat.PA8, 1, pal, [0])).ToRgba()[3]);
    }

    [Fact]
    public void Reads_mip_chain()
    {
        var pal = Palette(256, i => ((byte)i, 0, 0, 255));
        var tex = Texture.Read(Build(4, 2, TexFormat.P8, 3, pal, new byte[8], new byte[2], [7]));
        Assert.Equal(3, tex.Mips.Count);
        Assert.Equal((1, 1), tex.MipSize(2));
        Assert.Equal(7, tex.ToRgba(2)[0]);
    }

    [Fact]
    public void Rejects_truncated_and_oversized_data()
    {
        var pal = Palette(256, _ => (0, 0, 0, 255));
        Assert.Throws<InvalidDataException>(() => Texture.Read(Build(4, 4, TexFormat.P8, 1, pal, new byte[15])));
        Assert.Throws<InvalidDataException>(() => Texture.Read(Build(4, 4, TexFormat.P8, 1, pal, new byte[17])));
    }

    [Fact]
    public void Png_has_valid_signature_and_chunks()
    {
        using var ms = new MemoryStream();
        PngWriter.Write(ms, 2, 2, new byte[16]);
        var png = ms.ToArray();
        Assert.Equal([0x89, (byte)'P', (byte)'N', (byte)'G'], png[..4]);
        Assert.Equal("IHDR"u8.ToArray(), png[12..16]);
        Assert.Equal("IEND"u8.ToArray(), png[^8..^4]);
    }

    [GameFact]
    public void Every_texture_in_assets_decodes()
    {
        using var a = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var textures = a.Entries.Where(e => e.Name.EndsWith(".tex")).DistinctBy(e => e.Name).ToList();
        Assert.Equal(1_718, textures.Count);
        Parallel.ForEach(textures, e =>
        {
            var tex = Texture.Read(a.Read(e));
            Assert.Equal(tex.Width * tex.Height * 4, tex.ToRgba().Length);
        });
    }
}

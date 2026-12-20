using System.Buffers.Binary;

namespace MC3DE.Formats.Textures;

/// <summary>Pixel formats seen in .tex files. All are palettized.</summary>
public enum TexFormat : ushort
{
    /// <summary>8-bit indices, 256-colour palette (its alpha is 255 in every file).</summary>
    P8 = 1,
    /// <summary>8-bit indices, 256-colour palette with alpha.</summary>
    PA8 = 14,
    /// <summary>4-bit indices, 16-colour palette; 18 images carry alpha (e.g. `hud_messageon_en`).</summary>
    P4 = 15,
    /// <summary>4-bit indices, 16-colour palette with alpha.</summary>
    PA4 = 16,
}

/// <summary>
/// A .tex texture from ASSETS.DAT.
/// <code>
/// 0x00 u16 width
/// 0x02 u16 height
/// 0x04 u16 format       (TexFormat)
/// 0x06 u16 mipCount     (>= 1)
/// 0x08 u16 flags        (unknown; usually 1)
/// 0x0A u32 flags2       (unknown; 0 or 0x00010001, e.g. fonts)
/// 0x0E palette          16 or 256 x BGRA8 (blue first; alpha 0-255, no PS2 CLUT swizzle). Shown by the 27
///                       `vehicle/shared_texture` images, whose PS2 copies in `shared_tex.ppf` (RGBA CLUTs) equal
///                       them with red and blue exchanged, and by `bluespot` / `orangespot` / `navsys_yellowgradient`
///      mip levels       linear indices, row-major, largest first; 4-bit packs low nibble first
/// </code>
/// The data is stored platform-neutral: no PS2 GS swizzling of pixels or palette.
/// </summary>
public sealed class Texture
{
    private const int HeaderSize = 14;

    public required int Width { get; init; }
    public required int Height { get; init; }
    public required TexFormat Format { get; init; }
    public required ushort Flags { get; init; }
    public required uint Flags2 { get; init; }

    /// <summary>Palette as stored: BGRA8, 4 bytes per entry.</summary>
    public required byte[] Palette { get; init; }

    /// <summary>Raw index data per mip level.</summary>
    public required IReadOnlyList<byte[]> Mips { get; init; }

    /// <summary>Already-decoded RGBA8 for level 0 (textures from other sources, e.g. pf05 slots).</summary>
    public byte[]? Rgba { get; init; }

    /// <summary>The PS2's own lower mip levels as RGBA8 (level 1 first), when decoded (city textures, F-05).</summary>
    public IReadOnlyList<byte[]>? RgbaLevels { get; init; }

    /// <summary>City textures: the 16 × 16 RGBA thumbnail the game draws instead once the object's draw level
    /// passes <see cref="LevelCount"/> (GU-111, CityThumbnails), or null.</summary>
    public byte[]? Thumbnail { get; init; }

    /// <summary>City textures: the texture object's level count (+0x86) that gates <see cref="Thumbnail"/>.</summary>
    public int LevelCount { get; init; }

    public int BitsPerIndex => Format is TexFormat.P4 or TexFormat.PA4 ? 4 : 8;
    /// <summary>
    /// Whether the palette holds any alpha below 255. The format does not decide it: the reader FUN_00524920 keeps
    /// the palette's alpha byte for 1 / 14 / 15 / 16 alike (FUN_00524870; DAT_0061C28C = 1 and never written).
    /// </summary>
    public bool HasAlpha => Enumerable.Range(0, Palette.Length / 4).Any(i => Palette[i * 4 + 3] != 255);

    public (int Width, int Height) MipSize(int level) => (Math.Max(1, Width >> level), Math.Max(1, Height >> level));

    public static Texture Read(ReadOnlySpan<byte> data)
    {
        if (data.Length < HeaderSize)
            throw new InvalidDataException("Texture is shorter than its header.");

        int width = BinaryPrimitives.ReadUInt16LittleEndian(data);
        int height = BinaryPrimitives.ReadUInt16LittleEndian(data[2..]);
        ushort formatValue = BinaryPrimitives.ReadUInt16LittleEndian(data[4..]);
        int mipCount = BinaryPrimitives.ReadUInt16LittleEndian(data[6..]);
        ushort flags = BinaryPrimitives.ReadUInt16LittleEndian(data[8..]);
        uint flags2 = BinaryPrimitives.ReadUInt32LittleEndian(data[10..]);

        if (!Enum.IsDefined((TexFormat)formatValue))
            throw new NotSupportedException($"Unknown texture format {formatValue}.");
        var format = (TexFormat)formatValue;
        if (width == 0 || height == 0 || mipCount == 0)
            throw new InvalidDataException($"Invalid texture dimensions {width}x{height}, {mipCount} mips.");

        int bits = format is TexFormat.P4 or TexFormat.PA4 ? 4 : 8;
        int paletteBytes = (1 << bits) * 4;
        int pos = HeaderSize;
        var palette = Take(data, ref pos, paletteBytes).ToArray();

        var mips = new List<byte[]>(mipCount);
        for (int level = 0; level < mipCount; level++)
        {
            int w = Math.Max(1, width >> level), h = Math.Max(1, height >> level);
            mips.Add(Take(data, ref pos, (w * h * bits + 7) / 8).ToArray());
        }
        if (pos != data.Length)
            throw new InvalidDataException($"Texture has {data.Length - pos} unexpected trailing bytes.");

        return new Texture
        {
            Width = width, Height = height, Format = format, Flags = flags, Flags2 = flags2,
            Palette = palette, Mips = mips,
        };
    }

    /// <summary>Expands a mip level to RGBA8 (4 bytes per pixel, row-major).</summary>
    public byte[] ToRgba(int level = 0)
    {
        if (Rgba is not null && level == 0) return (byte[])Rgba.Clone();
        var (w, h) = MipSize(level);
        var indices = Mips[level];
        var rgba = new byte[w * h * 4];
        for (int i = 0; i < w * h; i++)
        {
            int index = BitsPerIndex == 4 ? (indices[i >> 1] >> ((i & 1) * 4)) & 0xF : indices[i];
            // The palette is BGRA: red and blue are exchanged on the way out.
            rgba[i * 4] = Palette[index * 4 + 2];
            rgba[i * 4 + 1] = Palette[index * 4 + 1];
            rgba[i * 4 + 2] = Palette[index * 4];
            rgba[i * 4 + 3] = Palette[index * 4 + 3];
        }
        return rgba;
    }

    private static ReadOnlySpan<byte> Take(ReadOnlySpan<byte> data, ref int pos, int count)
    {
        if (pos + count > data.Length)
            throw new InvalidDataException("Texture data is truncated.");
        var slice = data.Slice(pos, count);
        pos += count;
        return slice;
    }
}

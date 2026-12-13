using System.Buffers.Binary;

namespace MC3DE.Formats.Textures;

/// <summary>
/// The city's 16 × 16 texture thumbnails (city.md "Streaming": city root +0x228, GU-111). The table is { u16 count,
/// u16 count, +0x04 → texels (0x80 bytes each: 16 rows of 16 4-bit indices, low nibble first), +0x08 → CLUTs (0x40
/// bytes each: 16 RGBA colours, alpha 0..128) }. A texture object's index (+0x88 bits 21..31) is 1-based, 0 = none
/// (FUN_002BA1F0 subtracts 1). The thumbnails share the exported level-0 images' row order. The game draws one in
/// place of the texture when its level count (+0x86) is below the draw level of the city object (FUN_002B8718 mode
/// 2, FUN_002B6508).
/// </summary>
public static class CityThumbnails
{
    /// <summary>The thumbnail index (1-based, 0 = none) of the texture object at <paramref name="objectOffset"/>.</summary>
    public static int Index(byte[] data, int objectOffset) =>
        objectOffset + 0x90 <= data.Length ? (int)((BinaryPrimitives.ReadUInt64LittleEndian(data.AsSpan(objectOffset + 0x88)) >> 21) & 0x7FF) : 0;

    /// <summary>The level count (+0x86) of the texture object at <paramref name="objectOffset"/>.</summary>
    public static int LevelCount(byte[] data, int objectOffset) => objectOffset + 0x87 <= data.Length ? data[objectOffset + 0x86] : 0;

    /// <summary>
    /// Thumbnail <paramref name="index"/> (1-based) of the resident city pack as 16 × 16 RGBA (alpha × 2, capped at
    /// 255), or null when the pack has no table or the index is out of range.
    /// </summary>
    public static byte[]? Read(byte[] data, int index)
    {
        if (index <= 0 || data.Length < 0x80 + 0x22C) return null;
        uint baseAddr = BinaryPrimitives.ReadUInt32LittleEndian(data);
        int Ptr(int at)
        {
            if (at < 0 || at + 4 > data.Length) return -1;
            uint p = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(at));
            long o = (long)p - baseAddr + 0x80;
            return p == 0 || o < 0x80 || o >= data.Length ? -1 : (int)o;
        }
        int table = Ptr(0x80 + 0x228);
        if (table < 0 || table + 12 > data.Length) return null;
        int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(table));
        int texels = Ptr(table + 4), cluts = Ptr(table + 8);
        int i = index - 1;
        if (i >= count || texels < 0 || cluts < 0 || texels + 0x80 * (i + 1) > data.Length || cluts + 0x40 * (i + 1) > data.Length) return null;
        var rgba = new byte[16 * 16 * 4];
        for (int p = 0; p < 256; p++)
        {
            byte b = data[texels + 0x80 * i + p / 2];
            int n = (p & 1) != 0 ? b >> 4 : b & 15;
            int c = cluts + 0x40 * i + 4 * n;
            rgba[4 * p] = data[c];
            rgba[4 * p + 1] = data[c + 1];
            rgba[4 * p + 2] = data[c + 2];
            rgba[4 * p + 3] = (byte)Math.Min(255, data[c + 3] * 2);
        }
        return rgba;
    }
}

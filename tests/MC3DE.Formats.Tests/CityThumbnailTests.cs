using System.Buffers.Binary;
using MC3DE.Formats.Textures;
using Xunit;

namespace MC3DE.Formats.Tests;

public class CityThumbnailTests
{
    [Fact]
    public void Thumbnails_decode_low_nibble_first_through_a_one_based_index()
    {
        const uint baseAddr = 0x100000;
        var data = new byte[0x1000];
        BinaryPrimitives.WriteUInt32LittleEndian(data, baseAddr);
        int table = 0x400, texels = 0x500, cluts = 0x700;
        uint Va(int file) => (uint)(file - 0x80) + baseAddr;
        BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(0x80 + 0x228), Va(table));
        BinaryPrimitives.WriteUInt16LittleEndian(data.AsSpan(table), 2);
        BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(table + 4), Va(texels));
        BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(table + 8), Va(cluts));
        // Entry 2 (index 1): first byte 0x21 = pixel 0 colour 1, pixel 1 colour 2.
        data[texels + 0x80] = 0x21;
        new byte[] { 10, 20, 30, 128 }.CopyTo(data, cluts + 0x40 + 4);
        new byte[] { 40, 50, 60, 64 }.CopyTo(data, cluts + 0x40 + 8);
        var rgba = CityThumbnails.Read(data, 2)!;
        Assert.Equal(new byte[] { 10, 20, 30, 255, 40, 50, 60, 128 }, rgba[..8]);
        Assert.Null(CityThumbnails.Read(data, 0));
        Assert.Null(CityThumbnails.Read(data, 3));
    }
}

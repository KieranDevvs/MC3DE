using System.Buffers.Binary;
using MC3DE.Formats.Animation;

namespace MC3DE.Formats.Tests;

public class AnimTests
{
    [Fact]
    public void Reads_frames_and_channels()
    {
        var d = new byte[28 + 2 * 3 * 4];
        "ANI1"u8.CopyTo(d);
        BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(4), 1);
        BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(8), 2);
        BinaryPrimitives.WriteUInt32LittleEndian(d.AsSpan(12), 3);
        BinaryPrimitives.WriteSingleLittleEndian(d.AsSpan(28 + 4 * 4), 0.5f);
        var a = Anim.Read(d);
        Assert.True(a.Loops);
        Assert.Equal(2, a.Frames.Length);
        Assert.Equal(0.5f, a.Frames[1][1]);
    }

    [Fact]
    public void Every_extracted_anim_reads()
    {
        var dir = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets");
        if (!Directory.Exists(dir)) return;
        foreach (var f in Directory.EnumerateFiles(dir, "*.anim", SearchOption.AllDirectories))
            Anim.Read(File.ReadAllBytes(f));
    }
}

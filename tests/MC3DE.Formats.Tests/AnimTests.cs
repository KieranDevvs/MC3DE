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

public class SAnimTests
{
    [Fact]
    public void Decodes_absolute_and_delta_values()
    {
        // 1 frame... two frames of 2 values, shift 1: frame 0 absolute (4, -2) -> (2, -1); frame 1 s8 +2, unchanged.
        var d = new List<byte>();
        d.AddRange("aniD"u8.ToArray());
        foreach (int v in new[] { 2, 2, 1, 0, 0 }) d.AddRange(BitConverter.GetBytes(v));
        int f0 = d.Count;
        d.Add(0b1111);
        d.AddRange(BitConverter.GetBytes(4));
        d.AddRange(BitConverter.GetBytes(-2));
        int f1 = d.Count;
        d.Add(0b0001);
        d.Add(2);
        var bytes = d.ToArray();
        BitConverter.GetBytes(f0).CopyTo(bytes, 16);
        BitConverter.GetBytes(f1).CopyTo(bytes, 20);
        var frames = SAnim.Read(bytes);
        Assert.Equal([2f, -1f], frames[0]);
        Assert.Equal([3f, -1f], frames[1]);
    }

    [Fact]
    public void Extracted_sanims_match_their_anim_twins()
    {
        var dir = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets", "cutscene");
        if (!Directory.Exists(dir)) return;
        foreach (var s in Directory.EnumerateFiles(dir, "*.sanim", SearchOption.AllDirectories))
        {
            var twin = Path.ChangeExtension(s, ".anim");
            var frames = SAnim.Read(File.ReadAllBytes(s));
            if (!File.Exists(twin)) continue;
            var anim = Anim.Read(File.ReadAllBytes(twin));
            Assert.Equal(anim.Frames.Length, frames.Length);
            for (int f = 0; f < frames.Length; f++)
                for (int c = 0; c < 8; c++)
                    Assert.True(Math.Abs(anim.Frames[f][c] - frames[f][c]) < 1e-3f, $"{s} frame {f} channel {c}");
        }
    }
}

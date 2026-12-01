using MC3DE.Formats.Imaging;

namespace MC3DE.Formats.Tests;

public class PssTests
{
    [Fact]
    public void Ima_matches_the_reference_steps()
    {
        int s = 0, i = 0;
        var o = new short[4];
        Pss.DecodeIma([0x70, 0x8F], o, ref s, ref i);
        // nibble 7: step 7 -> 7>>3 + 7 + 3 + 1 = 11, index 8; nibble 0: step 16 -> 2, index 7;
        // nibble 8: step 14 -> -1, index 6; nibble F: step 13 -> -(1 + 13 + 6 + 3) = -23, index 14.
        Assert.Equal([11, 13, 12, -11], o);
        Assert.Equal(14, i);
    }

    [Fact]
    public void Disc_movies_demux_and_decode_smoothly()
    {
        var path = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "game", "VIDEO", "SDLOGO.PSS");
        if (!File.Exists(path)) return;
        var m = Pss.Demux(File.ReadAllBytes(path));
        Assert.Equal((1, 12000, 2, 0x200), (m.AudioType, m.AudioHeaderRate, m.Channels, m.Interleave));
        Assert.Equal([0, 0, 1, 0xB3], m.Video[..4]); // MPEG sequence header
        var pcm = Pss.DecodeAudio(m);
        // 384,000 ADPCM bytes -> 384,000 samples per channel = 8 s at 48 kHz (the video runs 8.01 s).
        Assert.Equal(384000 * 2, pcm.Length);
        double amp = 0, diff = 0;
        for (int k = 2; k < pcm.Length; k++) { amp += Math.Abs(pcm[k]); diff += Math.Abs(pcm[k] - pcm[k - 2]); }
        Assert.True(diff < amp / 4, $"diff {diff} amp {amp}");
    }
}

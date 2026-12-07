using MC3DE.Formats.Ps2;
using Xunit;

namespace MC3DE.Formats.Tests;

public class GsMemoryTests
{
    /// <summary>The GS local-memory emulation agrees with the standard PSMT4-as-PSMCT32 unswizzle at the sizes where that
    /// one is known to be right (every city level 0): 64 × 64 uploaded as 32 × 16 PSMCT32 (TBW 1), 128 × 128 as 64 × 32
    /// (TBW 2), 128 × 64 as 32 × 32 (TBW 2).</summary>
    [Theory]
    [InlineData(64, 64, 32, 16, 1)]
    [InlineData(128, 128, 64, 32, 2)]
    [InlineData(128, 64, 32, 32, 2)]
    public void T4_read_after_a_ct32_upload_matches_the_unswizzle(int w, int h, int uw, int uh, int tbw)
    {
        var src = new byte[w * h / 2];
        new Random(w * 7 + h).NextBytes(src);
        var expected = Gs.UnswizzleT4(src, w, h);
        var actual = Gs.ReadT4AfterUpload(src, uw, uh, Psm.Ct32, w, h, tbw);
        Assert.Equal(expected, actual);
    }

    /// <summary>A native PSMT4 upload read back as PSMT4 at the same width is the host's linear order.</summary>
    [Fact]
    public void T4_native_upload_reads_back_linear()
    {
        var src = new byte[16 * 16 / 2];
        new Random(3).NextBytes(src);
        var idx = Gs.ReadT4AfterUpload(src, 16, 16, Psm.T4, 16, 16, 1);
        for (int i = 0; i < 256; i++) Assert.Equal((src[i >> 1] >> ((i & 1) * 4)) & 0xF, idx[i]);
    }
}

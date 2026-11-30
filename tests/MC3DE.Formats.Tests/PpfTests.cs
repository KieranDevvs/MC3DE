using MC3DE.Formats.Archives;
using MC3DE.Formats.Ps2;

namespace MC3DE.Formats.Tests;

public class PpfTests
{
    [Fact]
    public void Tex0_decodes_size_and_format()
    {
        // From tire.ppf slot 0: 128x128 PSMT8 with alpha.
        var t = new Tex0(0x20000005_DD308000);
        Assert.Equal(128, t.Width);
        Assert.Equal(128, t.Height);
        Assert.Equal(Psm.T8, t.Psm);
        Assert.True(t.HasAlpha);
        Assert.Equal(2, t.Tbw);
    }

    [Fact]
    public void Csm1_swaps_entries_8_15_with_16_23()
    {
        Assert.Equal(16, Gs.Csm1(8));
        Assert.Equal(8, Gs.Csm1(16));
        Assert.Equal(0, Gs.Csm1(0));
        Assert.Equal(40, Gs.Csm1(48)); // 48 = block 32 + 16 -> block 32 + 8
        Assert.Equal(48, Gs.Csm1(40));
    }

    [GameFact]
    public void Vehicle_packs_decode_every_texture()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        foreach (var (path, expected) in new[] { ("resources/vehicle/tire.ppf", 294), ("resources/vehicle/rim.ppf", 881) })
        {
            var pack = new PpfPack(assets.Read(assets.Entries.First(e => e.Name == path)));
            int count = 0;
            for (int s = 0; s < pack.Slots.Count; s++)
                foreach (var t in pack.Textures(s))
                {
                    Assert.Equal(t.Tex0.Width * t.Tex0.Height * 4, pack.DecodeRgba(t).Length);
                    count++;
                }
            Assert.Equal(expected, count);
        }
    }
}

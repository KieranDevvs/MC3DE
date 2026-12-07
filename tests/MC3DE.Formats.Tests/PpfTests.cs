using MC3DE.Formats.Archives;
using MC3DE.Formats.Ps2;
using MC3DE.Formats.Textures;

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
    public void Shared_texture_slots_hold_the_tex_twins()
    {
        // shared_tex.ppf slot images (described by decal.pck's registered texture objects) equal the plain .tex files
        // of vehicle/shared_texture, whose palettes are BGRA (GU-39).
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        byte[] Read(string name) => assets.Read(assets.Entries.First(e => e.Name == name));
        var pack = new PpfPack(Read("resources/vehicle/shared_tex.ppf"));
        Assert.Equal(17, Enumerable.Range(0, 17).Count(s => pack.Blocks(s).Count > 0));
        Assert.Equal(29, Enumerable.Range(0, 17).Sum(s => pack.Blocks(s).Count));
        foreach (var (name, slot, block, tex0, indexBytes) in new[]
        {
            ("tl1elgte_01", 0, 0, 0x20000005_DD308000UL, 16384),
            ("checker", 0, 2, 0x20000005_55304000UL, 1024),
            ("grill_00", 10, 0, 0x20000005_99304000UL, 4096),
            ("kazada_00", 14, 0, 0x20000005_DD308000UL, 16384),
        })
        {
            var (offset, _) = pack.Blocks(slot)[block];
            var t = new PpfTexture(slot, 0, offset + 0x90, new Tex0(tex0), indexBytes, indexBytes + 1024, name);
            var ps2 = pack.DecodeRgba(t);
            var pc = Texture.Read(Read($"vehicle/shared_texture/texture/{name}.tex")).ToRgba();
            Assert.Equal(pc.Length, ps2.Length);
            for (int i = 0; i < pc.Length; i++)
                Assert.True(Math.Abs(pc[i] - ps2[i]) <= ((i & 3) == 3 ? 1 : 0), $"{name} byte {i}: {pc[i]} vs {ps2[i]}");
        }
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

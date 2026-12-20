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
            var t = new PpfTexture(slot, 0, offset + 0x90, new Tex0(tex0), indexBytes, indexBytes + 1024, name, offset + 0x90 + indexBytes, slot, 0);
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
        foreach (var (path, expected) in new[] { ("resources/vehicle/tire.ppf", 294), ("resources/vehicle/rim.ppf", 881), ("resources/vehicle/brake.ppf", 46), ("resources/vehicle/rider.ppf", 73) })
        {
            var pack = new PpfPack(assets.Read(assets.Entries.First(e => e.Name == path)));
            int count = 0;
            for (int s = 0; s < pack.Slots.Count; s++)
                foreach (var t in pack.Textures(s))
                {
                    Assert.Equal(t.Tex0.Width * t.Tex0.Height * 4, pack.DecodeRgba(t).Length);
                    Assert.NotNull(t.Name);
                    count++;
                }
            Assert.Equal(expected, count);
        }
    }

    /// <summary>
    /// A slot with two textures of one size: each reads its own image block (+0x4C) and the CLUT at the last level's
    /// u16 +0x80; one whose handle (+0x50) names another slot reads that slot.
    /// </summary>
    [Fact]
    public void Slot_textures_read_the_block_their_object_names()
    {
        const int block = 0x90 + 64 + 1024 + 0x70, sector = 2048;
        var data = new byte[sector * 5];
        void U32(int at, uint v) => BitConverter.TryWriteBytes(data.AsSpan(at), v);
        "pf05"u8.CopyTo(data);
        U32(4, 2);
        U32(12, 2u << 20 | 1);
        U32(16, 2u << 20 | 3);
        for (int i = 0; i < 2; i++)
        {
            int at = sector + i * block;
            U32(at + 0x10, 0xCDCDCDCD);
            data.AsSpan(at + 0x90, 64).Fill(1);
            U32(at + 0x90 + 64 + 4, i == 0 ? 0x800000FFu : 0x8000FF00u);
        }
        // An 8 x 8 PSMT8 level uploaded in its own format.
        void Texture(int at, int offset, uint handle)
        {
            U32(at, PpfPack.TextureVtable);
            U32(at + 8, 3 | 3 << 5 | 0x13 << 10);
            U32(at + 12, 5u << 16 | 1);
            BitConverter.TryWriteBytes(data.AsSpan(at + 16), 1UL << 14 | 0x13UL << 20 | 3UL << 26 | 3UL << 30 | 1UL << 34);
            U32(at + 0x4C, (uint)offset);
            U32(at + 0x50, handle);
            U32(at + 0x80, 4);
            data[at + 0x86] = 1;
        }
        Texture(sector + 2 * block + 0x40, 0, 0);
        Texture(sector + 2 * block + 0x100, block, 0);
        Texture(3 * sector + 0x100, block, 5u << 23);
        var pack = new PpfPack(data);
        var own = pack.Textures(0);
        Assert.Equal(2, own.Count);
        Assert.Equal(new byte[] { 255, 0, 0 }, pack.DecodeRgba(own[0])[..3]);
        Assert.Equal(new byte[] { 0, 255, 0 }, pack.DecodeRgba(own[1])[..3]);
        var other = Assert.Single(pack.Textures(1));
        Assert.Equal(0, other.DataSlot);
        Assert.Equal(new byte[] { 0, 255, 0 }, pack.DecodeRgba(other)[..3]);
    }
}

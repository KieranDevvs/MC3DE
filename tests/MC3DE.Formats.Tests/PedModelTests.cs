using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;

namespace MC3DE.Formats.Tests;

public class PedModelTests
{
    [GameFact]
    public void City_ped_packs_hold_four_bodies_at_three_detail_levels()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        byte[] Read(string name) => assets.Read(assets.Entries.First(e => e.Name == name));

        var sd = PedModel.ReadAll(Read("resources/city/sd_peds.pck"));
        Assert.Equal([611, 399, 229, 649, 367, 226, 634, 361, 224, 601, 360, 229], sd.Select(m => m.VertexCount));
        Assert.Equal(0x5D840, sd[0].Offset);
        Assert.Equal(132, sd.Sum(m => m.Batches.Sum(b => b.Count)));   // one per MSCAL 8 in the pack
        Assert.Equal([0, 1], sd[0].BatchShaders);

        foreach (var city in new[] { "atlanta", "detroit", "sd", "tokyo" })
        {
            byte[] pck = Read($"resources/city/{city}_peds.pck");
            var models = PedModel.ReadAll(pck);
            Assert.Equal(12, models.Count);
            var bodies = PedModel.ReadBodies(pck);
            string prefix = city switch { "atlanta" => "ATL", "detroit" => "DET", "sd" => "SAN", _ => "TOK" };
            Assert.Equal(new[] { "mped01", "mped02", "fped01", "fped02" }.Select(n => prefix + n), bodies.Select(b => b.Name));
            foreach (var body in bodies)
            {
                Assert.Equal(22, body.Bones.Count);
                Assert.Equal(["root", "spine_01", "spine_02", "neck", "head"], body.Bones.Take(5).Select(b => b.Name[^(b.Name.EndsWith("_root") ? 4 : b.Name.Length)..]));
                Assert.Equal(-1, body.Bones[0].Parent);
                Assert.Equal(16, body.Looks.Count);
                foreach (var lod in body.Lods)
                {
                    // The batch with the most head (bone 4) vertices takes the face / skin (`a`) texture in every look
                    // and the largest other batch the clothing (`b`); bare skin elsewhere (San Diego fped01's legs,
                    // Detroit mped01's hands) is drawn with `a` too.
                    int Most(Func<RiderVertex, bool> on) => Enumerable.Range(0, lod.Batches.Count)
                        .MaxBy(bi => lod.Batches[bi].SelectMany(p => p.Vertices).Count(on));
                    int headBatch = Most(v => v.Bone0 == 4);
                    int legBatch = Enumerable.Range(0, lod.Batches.Count).Where(bi => bi != headBatch)
                        .MaxBy(bi => lod.Batches[bi].Sum(p => p.Vertices.Length));
                    foreach (var look in body.Looks)
                    {
                        Assert.True(look[lod.BatchShaders[headBatch]][^6] == 'a', $"{body.Name} head batch {headBatch}: {string.Join("/", look)}");
                        Assert.True(look[lod.BatchShaders[legBatch]][^6] == 'b', $"{body.Name} clothing batch {legBatch}: {string.Join("/", look)}");
                    }
                }
                for (int k = 0; k < 16; k++)
                {
                    var faces = body.Looks[k].Single(n => n[^6] == 'a');
                    var clothes = body.Looks[k].Single(n => n[^6] == 'b');
                    bool aFirst = body.Looks[0][0][^6] == 'a';
                    Assert.Equal(body.Name + "a" + (aFirst ? k / 4 + 1 : k % 4 + 1) + ".tex", faces);
                    Assert.Equal(body.Name + "b" + (aFirst ? k % 4 + 1 : k / 4 + 1) + ".tex", clothes);
                }
            }
            var textures = PedModel.ReadTextures(pck);
            Assert.Equal(32, textures.Count);
            foreach (var body in bodies)
                foreach (var part in new[] { "a", "b" })
                    for (int i = 1; i <= 4; i++)
                    {
                        var t = textures[$"{body.Name}{part}{i}.tex"];
                        Assert.Equal(t.Tex0.Width * t.Tex0.Height * 4, Textures.CityTextures.DecodeRgba(pck, t).Length);
                    }
            Assert.Equal(models.Select(m => m.Offset), bodies.SelectMany(b => b.Lods).Select(m => m.Offset));    // the bodies own the meshes in file order
            for (int body = 0; body < 4; body++)
            {
                var lods = models.Skip(body * 3).Take(3).Select(m => m.VertexCount).ToArray();
                Assert.True(lods[0] > lods[1] && lods[1] > lods[2], $"{city} body {body}: {string.Join(",", lods)}");
            }
            foreach (var v in models.SelectMany(m => m.Batches).SelectMany(b => b).SelectMany(p => p.Vertices))
            {
                Assert.InRange(v.Bone0, 0, 21);                  // the 22-bone pedestrian skeleton (anim.md)
                Assert.InRange(v.Bone1, 0, 21);
                Assert.InRange(v.Bone2, 0, 21);
                Assert.InRange(v.Weight0 + v.Weight1 + v.Weight2, 0.99f, 1.01f);
                Assert.InRange(v.Position.Length(), 0f, 2f);
            }
            Assert.InRange(models.SelectMany(m => m.Batches).SelectMany(b => b).SelectMany(p => p.Vertices).Max(v => v.Position.Y), 1.6f, 2f);
        }
    }
}

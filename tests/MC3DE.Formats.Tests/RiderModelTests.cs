using System.Numerics;
using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;

namespace MC3DE.Formats.Tests;

public class RiderModelTests
{
    [GameFact]
    public void Rider_slots_decode_to_bind_pose_skinned_meshes()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        byte[] Read(string name) => assets.Read(assets.Entries.First(e => e.Name == name));
        var pack = new PpfPack(Read("resources/vehicle/rider.ppf"));
        var blocks = RiderModel.ModelBlocks(Read("resources/vehicle/decal.pck"));

        Assert.Equal(70, pack.Slots.Count);
        Assert.Equal(Enumerable.Range(0, 70), blocks.Keys.Order());
        Assert.Equal(0x4500, blocks[0]);
        Assert.Equal(0x4680, blocks[6]);

        var first = RiderModel.Read(pack.Slot(0), blocks[0]);
        Assert.Equal(7, first.Batches.Count);
        Assert.Equal(2014, first.VertexCount);
        Assert.Equal(1790, first.TriangleCount);
        Assert.Equal(34, first.BoneCount);
        Assert.Equal(0.937f, first.BoundingSphere.W, 3);
        Assert.Equal(["root", "spine_01", "spine_02", "spine_03", "neck", "head", "visor"], first.Bones.Take(7).Select(b => b.Name));
        Assert.Equal("toe_r", first.Bones[33].Name);
        Assert.Equal(3, first.Bones[9].Parent);           // clavicle_l under spine_03
        Assert.Equal(16, first.Bones[9].Mirror);          // ↔ clavicle_r
        Assert.Equal(25, first.Bones[26].Parent);         // hip_l under pelvis
        Assert.Equal(["rider_skin.shadert", "rider_cloth.shadert", "rider_chrome.shadert", "rider_leathers.shadert",
            "rider_helmet_shiny.shadert"], first.Shaders);
        Assert.Equal([0, 1, 1, 2, 3, 2, 4], first.BatchShaders);
        // The shaders' %0 binding is the slot's own atlas, the texture object at +0x5120.
        Assert.Equal([0x5120, 0x5120, null, 0x5120, 0x5120], first.ShaderTextures.Select(t => t.ObjectOffset));
        Assert.Equal([null, "vp_cj_01_x", "__envmap__", "vp_cj_01_x", "vp_cj_01_x"], first.ShaderTextures.Select(t => t.Name));
        Assert.Contains(pack.Textures(0), t => t.ObjectOffset == 0x5120 && t.Name == "vp_cj_01_x");
        // 3 root translations + 3 rotations per bone = the rider animations' 105 channels (anim.md).
        Assert.Equal(105, 3 + 3 * first.BoneCount);

        int vertices = 0, triangles = 0;
        for (int slot = 0; slot < 70; slot++)
        {
            var model = RiderModel.Read(pack.Slot(slot), blocks[slot]);
            foreach (var r in model.ShaderTextures)
                Assert.True(r.ObjectOffset is { } o ? pack.Textures(slot).Any(t => t.ObjectOffset == o) : r.Name is not null, $"slot {slot} {r}");
            Assert.All(model.BatchShaders, i => Assert.InRange(i, 0, model.Shaders.Count - 1));
            vertices += model.VertexCount;
            triangles += model.TriangleCount;
            foreach (var bone in model.Bones)
            {
                // The stored bind position is the parent's plus the local offset; no bind rotations.
                Assert.Equal(Vector3.Zero, bone.Euler);
                var expect = bone.Parent < 0 ? bone.Offset : model.Bones[bone.Parent].BindPosition + bone.Offset;
                Assert.True(Vector3.Distance(expect, bone.BindPosition) < 1e-4f, $"slot {slot} bone {bone.Name}");
                // The mirror FUN_00458908 reads the channel flags +0x10 (root: x / y / z translation 0x80 / 0x100 / 0x200
                // and rotations 2 / 4 / 8; the others the rotations) and the paired bone +0x3C (rider.rs `mirror`).
                Assert.Equal(bone.Index == 0 ? (ushort)0x238E : (ushort)0x200E, bone.Flags);
                if (bone.Mirror >= 0)
                    Assert.Equal(bone.Index, model.Bones[bone.Mirror].Mirror);
            }
            var centre = new Vector3(model.BoundingSphere.X, model.BoundingSphere.Y, model.BoundingSphere.Z);
            foreach (var packet in model.Batches.SelectMany(b => b))
            {
                // Every strip packet opens with two vertices that close no triangle.
                Assert.True(packet.Adc[0] && packet.Adc[1]);
                foreach (var v in packet.Vertices)
                {
                    // Slots 24..26 have a foot vertex 0.023 outside the stored sphere.
                    Assert.True(Vector3.Distance(v.Position, centre) <= model.BoundingSphere.W + 0.025f);
                    Assert.True(v.Bone0 < model.BoneCount && v.Bone1 < model.BoneCount && v.Bone2 < model.BoneCount,
                        $"slot {slot} bones {v.Bone0} {v.Bone1} {v.Bone2}");
                    Assert.Equal(1f, v.Weight0 + v.Weight1 + v.Weight2, 2);
                }
            }
        }
        Assert.Equal(118953, vertices);
        Assert.Equal(100567, triangles);
    }

    [GameFact]
    public void Rider_slots_stream_three_cloth_clips()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        byte[] Read(string name) => assets.Read(assets.Entries.First(e => e.Name == name));
        var pack = new PpfPack(Read("resources/vehicle/rider.ppf"));
        var cloth = RiderModel.ClothBlocks(Read("resources/vehicle/decal.pck"));

        Assert.Equal(new[] { 0x11F00, 0x123E0, 0x12890 }, cloth[0]);
        var clips = Enumerable.Range(0, 70).Select(slot =>
            cloth[slot].Select(b => RiderModel.ReadCloth(pack.Slot(slot).ToArray(), b)).ToList()).ToList();
        Assert.All(clips, c => Assert.Equal(3, c.Count));
        Assert.Equal(["cjrider_cloth_slow", "cjrider_cloth_med", "cjrider_cloth_fast"], clips[0].Select(c => c.Name));
        Assert.Equal([16, 10, 8], clips[0].Select(c => c.Frames));
        // 41 riders animate their clothes; the other 29 carry empty placeholders (no frames, no channels).
        Assert.Equal(41, clips.Count(c => c.All(x => x.Frames > 0)));
        Assert.Equal(29, clips.Count(c => c.All(x => x.Frames == 0)));
        foreach (var clip in clips.SelectMany(c => c).Where(c => c.Frames > 0))
        {
            Assert.Equal(105, clip.Channels);
            for (int f = 0; f < clip.Frames; f++)
                Assert.All(clip.Sample(f), v => Assert.True(float.IsFinite(v) && MathF.Abs(v) < 10));
        }
        Assert.All(clips.Where(c => c[0].Frames > 0), c =>
            Assert.Equal(["_cloth_slow", "_cloth_med", "_cloth_fast"], c.Select(x => x.Name[x.Name.LastIndexOf("_cloth")..])));
    }
}

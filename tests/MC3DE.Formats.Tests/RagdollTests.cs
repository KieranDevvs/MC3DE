using MC3DE.Formats.Physics;

namespace MC3DE.Formats.Tests;

public class RagdollTests
{
    static readonly string Tune = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets", "tune");

    [Fact]
    public void Pedestrian_ragdolls_have_a_root_and_four_limb_joints()
    {
        var dir = Path.Combine(Tune, "creature");
        if (!Directory.Exists(dir)) return;
        var files = Directory.GetFiles(dir, "*.rag");
        Assert.Equal(4, files.Length);
        foreach (var f in files)
        {
            var r = Ragdoll.Read(File.ReadAllText(f));
            Assert.Equal(4, r.NumLinks);
            Assert.Equal("spine_01", r.IcsBone);
            Assert.Equal(["root", "spine_01", "spine_02", "pelvis", "neck", "head", "clavicle_l", "clavicle_r"], r.FixedBones);
            Assert.Equal(5, r.Bounds.Count);
            Assert.Equal(RagdollJoint.None, r.Bounds[0].Type);
            Assert.All(r.Bounds.Skip(1), b => Assert.Equal(RagdollJoint.Ball, b.Type));
            Assert.Equal(["hip_l", "hip_r", "shoulder_l", "shoulder_r"], r.Bounds.Skip(1).Select(b => b.AnchorBone));
            Assert.Equal(["knee_l", "ankle_l"], r.Bounds[1].Bones);
            Assert.Equal([0, 1, 2, 3], r.Bounds.Skip(1).Select(b => b.Link));
        }
    }

    [Fact]
    public void Rider_ragdoll_has_twelve_joints_without_a_root_bound()
    {
        var f = Path.Combine(Tune, "rider", "rider.rag");
        if (!File.Exists(f)) return;
        var r = Ragdoll.Read(File.ReadAllText(f));
        Assert.Equal(12, r.NumLinks);
        Assert.Equal("root", r.IcsBone);
        Assert.Empty(r.FixedBones);
        Assert.Equal(12, r.Bounds.Count);
        Assert.Equal(7, r.Bounds.Count(b => b.Type == RagdollJoint.Ball));
        Assert.Equal(5, r.Bounds.Count(b => b.Type == RagdollJoint.Elbow));
        Assert.Equal(Enumerable.Range(0, 12), r.Bounds.Select(b => b.Link));
        // No anchorBone: the first bones: name is the anchor (FUN_00446958).
        Assert.Equal("root", r.Bounds[0].AnchorBone);
        Assert.Equal(["spine_01", "pelvis"], r.Bounds[0].Bones);
        Assert.Equal(-1, r.Bounds[0].Parent);
        Assert.Equal(0.03f, r.Bounds[0].Flex);
    }
}

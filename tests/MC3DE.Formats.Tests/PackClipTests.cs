using MC3DE.Formats.Animation;
using System.Numerics;
using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;

namespace MC3DE.Formats.Tests;

public class PackClipTests
{
    [GameFact]
    public void Bike_packs_hold_42_sampled_rider_clips()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var packs = assets.Entries
            .Where(e => e.Name.StartsWith("resources/vehicle/vp_") && e.Name.EndsWith("_g.pck"))
            .DistinctBy(e => e.Name)
            .Select(e => (e.Name, Clips: PackClip.ReadAll(assets.Read(e))))
            .Where(p => p.Clips.Count > 0)
            .ToList();

        Assert.Equal(12, packs.Count);
        Assert.All(packs, p => Assert.Equal(42, p.Clips.Count));
        // Every pack stores the same clips in the same order (the request clips first, then the state clips).
        static IEnumerable<string> Suffixes(string pack, IReadOnlyList<PackClip> clips)
        {
            string prefix = Path.GetFileName(pack)[..^"_g.pck".Length] + "_";
            return clips.Select(c => c.Name.StartsWith(prefix) ? c.Name[prefix.Length..] : c.Name);
        }
        var ducati = packs.Single(p => p.Name.EndsWith("vp_ducati_999r_04_g.pck")).Clips;
        Assert.Equal("vp_ducati_999r_04_steer_stop", ducati[0].Name);
        Assert.Equal("rider_loop_right", ducati[41].Name);
        var order = Suffixes("vp_ducati_999r_04_g.pck", ducati).ToList();
        foreach (var (name, clips) in packs) Assert.Equal(order, Suffixes(name, clips));

        // The vehicle's clip table: requests 0..16 are the first 17 clips; states follow (eject → fly → loop chains).
        var table = PackClip.ReadTable(assets.Read(assets.Entries.First(e => e.Name.EndsWith("vp_ducati_999r_04_g.pck"))));
        Assert.Equal(Enumerable.Range(0, 17), table.Take(17));
        Assert.Equal([17, 18, 19, 20, 21, 22, 23, -1, -1, -1, 25, 24, 26, 27, 28, 29, 30, 31, -1, -1, -1, 32, 33, 34, 35, 36,
            -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, 39, 40, 41], table.Skip(17));
        Assert.All(packs, p => Assert.Equal(table,
            PackClip.ReadTable(assets.Read(assets.Entries.First(e => e.Name == p.Name)))));

        var sit = ducati[18];
        Assert.Equal("vp_ducati_999r_04_idle_sit", sit.Name);
        Assert.Equal((60, 105, 38), (sit.Frames, sit.Channels, sit.Tracks));
        Assert.Equal(67, sit.Map.Count(m => m == 0xFF));
        var f30 = sit.Sample(30);
        Assert.Equal([0f, 0.983f, 0.249f, -0.7728f], f30.Take(4).Select(v => MathF.Round(v, 4)));

        // Posed on rider slot 0's skeleton, steer_med is the crouched riding pose (forward is −z): knees bent ahead
        // of the hips, hands ahead of the head.
        var rider = RiderModel.Read(new PpfPack(assets.Read(assets.Entries.First(e => e.Name == "resources/vehicle/rider.ppf"))).Slot(0),
            RiderModel.ModelBlocks(assets.Read(assets.Entries.First(e => e.Name == "resources/vehicle/decal.pck")))[0]);
        var bones = rider.Bones.Select(b => (b.Parent, b.Offset)).ToList();
        var pose = PackClip.Pose(ducati[2].Sample(3), bones);
        Vector3 At(string name) => pose[rider.Bones.First(b => b.Name == name).Index].Translation;
        AssertNear(new(0.1575f, 0.9973f, 0.336f), At("root"));
        AssertNear(new(0.1179f, 1.2831f, -0.151f), At("head"));
        AssertNear(new(-0.1783f, 0.8801f, 0.1031f), At("knee_l"));
        AssertNear(new(0.267f, 0.8797f, -0.3657f), At("wrist_r"));
        Assert.Equal(Matrix4x4.Identity, PackClip.EulerMatrix(Vector3.Zero));

        // The one short clip (102 channels) leaves the last bone's channels as the previous clip set them.
        var shortClips = packs.SelectMany(p => p.Clips).Where(c => c.Channels != 105).ToList();
        Assert.Equal(["vp_wcc_eldiablo_r_03_impact_legflail"], shortClips.Select(c => c.Name));
        var buffer = ducati[2].Sample(3);
        float[] tail = buffer[102..];
        shortClips[0].SampleInto(0, buffer);
        Assert.Equal(tail, buffer[102..]);

        foreach (var clip in packs.SelectMany(p => p.Clips))
        {
            // Every track is used by exactly one channel, and all channels are root translation + 3 rotations per bone.
            Assert.Equal(Enumerable.Range(0, clip.Tracks), clip.Map.Where(m => m != 0xFF).Select(m => (int)m).Order());
            Assert.Equal(0, clip.Channels % 3);
            for (int f = 0; f < clip.Frames; f++)
                Assert.All(clip.Sample(f), v => Assert.True(float.IsFinite(v) && MathF.Abs(v) < 10));
        }
    }

    static void AssertNear(Vector3 expected, Vector3 actual) =>
        Assert.True(Vector3.Distance(expected, actual) < 1e-3f, $"{expected} vs {actual}");
}

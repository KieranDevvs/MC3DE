using System.Numerics;
using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;
using Xunit.Abstractions;

namespace MC3DE.Formats.Tests;

public class PckMeshTests(ITestOutputHelper output)
{
    /// <summary>Every compiled mesh in every player-car package parses.</summary>
    [GameFact]
    public void Every_car_part_mesh_parses()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var packages = assets.Entries.Where(e => e.Name.StartsWith("vp_") && e.Name.EndsWith(".dat")).DistinctBy(e => e.Name).ToList();
        int meshes = 0, batches = 0;
        var failures = new List<string>();
        var uvMin = new Vector2(float.MaxValue);
        var uvMax = new Vector2(float.MinValue);
        var tmp = Path.Combine(Path.GetTempPath(), "mc3de-vp");
        Directory.CreateDirectory(tmp);

        foreach (var pkg in packages)
        {
            var path = Path.Combine(tmp, pkg.Name);
            File.WriteAllBytes(path, assets.Read(pkg));
            using var vp = GameArchive.Open(path);
            foreach (var e in vp.Entries.Where(e => e.Name.EndsWith(".mesh.pck")))
            {
                try
                {
                    var mesh = PckMesh.Read(vp.Read(e));
                    meshes++;
                    foreach (var b in mesh.Materials.SelectMany(m => m.Batches))
                    {
                        batches++;
                        foreach (var uv in b.Uvs) { uvMin = Vector2.Min(uvMin, uv); uvMax = Vector2.Max(uvMax, uv); }
                    }
                }
                catch (Exception ex) { failures.Add($"{pkg.Name}/{e.Name}: {ex.Message}"); }
            }
        }
        output.WriteLine($"{packages.Count} packages, {meshes} meshes, {batches} batches, UV range {uvMin} .. {uvMax}");
        foreach (var f in failures.Take(15)) output.WriteLine("FAIL " + f);
        Assert.Empty(failures);
    }
}

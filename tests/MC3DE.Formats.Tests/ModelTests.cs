using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;
using MC3DE.Formats.Text;
using Xunit.Abstractions;

namespace MC3DE.Formats.Tests;

public class ModelTests(ITestOutputHelper output)
{
    [Fact]
    public void Parses_tokens_blocks_and_strings()
    {
        var r = AgeText.Parse("Name \"#0\" Pos 2 { 1 2 }").Reader();
        Assert.Equal("Name", r.Token());
        Assert.Equal("#0", r.Token());
        Assert.Equal("Pos", r.Token());
        Assert.Equal(2, r.Int());
        var b = r.Block().Reader();
        Assert.Equal(1f, b.Float());
        Assert.Equal(2f, b.Float());
        Assert.True(r.AtEnd);
    }

    [Fact]
    public void Tristrip_becomes_alternating_triangles_and_skips_degenerates()
    {
        const string text = """
            { Skinned 0 PosSkin 0
              Pos 4 { 0 0 0  1 0 0  0 1 0  1 1 0 }
              Nrm 0 Cpv 0 Tex0 0 Tex1 0
              Adj 4 { P 0 P 1 P 2 P 3 }
              Mtl 1 { { Name "#3" Priority 32 Prim 1 { { Type TRISTRIP Priority 32 Idx 5 { 0 1 2 2 3 } } } } }
              Offset 0 }
            """;
        var mesh = Mesh.Read(AgeText.Parse(text));
        Assert.Equal(4, mesh.Vertices.Count);
        Assert.Equal(3, mesh.Materials[0].ShaderIndex);
        // windows (0,1,2) (1,2,2) (2,2,3): only the first is a real triangle
        Assert.Equal([0, 1, 2], mesh.Materials[0].Triangles);
    }

    [GameFact]
    public void Every_mesh_parses()
    {
        using var a = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var meshes = a.Entries.Where(e => e.Name.EndsWith(".mesh")).DistinctBy(e => e.Name).ToList();
        Assert.Equal(341, meshes.Count);
        var failures = new System.Collections.Concurrent.ConcurrentBag<string>();
        Parallel.ForEach(meshes, e =>
        {
            try { Mesh.Read(a.Read(e)); }
            catch (Exception ex) { failures.Add($"{e.Name}: {ex.Message}"); }
        });
        foreach (var f in failures.Take(20)) output.WriteLine(f);
        Assert.Empty(failures);
    }

    [GameFact]
    public void Every_model_loads()
    {
        using var a = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(a);
        var paths = loader.ModelPaths.ToList();
        output.WriteLine($"{paths.Count} models");
        int withParts = 0, warnings = 0;
        var failures = new List<string>();
        foreach (var p in paths)
        {
            try
            {
                var m = loader.Load(p);
                if (m.Parts.Count > 0) withParts++;
                warnings += m.Warnings.Count;
                foreach (var w in m.Warnings.Take(2)) output.WriteLine($"{p}: {w}");
            }
            catch (Exception ex) { failures.Add($"{p}: {ex.GetType().Name}: {ex.Message}"); }
        }
        foreach (var f in failures.Take(20)) output.WriteLine("FAIL " + f);
        output.WriteLine($"{withParts} with geometry, {warnings} warnings");
        Assert.Empty(failures);
    }
}

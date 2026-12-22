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

    [Fact]
    public void Program_15_scale_is_mem_42_before_the_instance_colour()
    {
        // GU-125 (vu1.md program 15): basecolor × (1 under modulate2x, else 128 / 255) / 128, alpha ((a + 1) >> 1) / 128.
        // A template without `basecolor` keeps the renderer's 0x80FFFFFF (255, alpha 255 here): (1, 1, 1, 1).
        var brake = ModelLoader.Program15Scale(("cpv_distort_vtx_dc", "modulate", 255, 255, 255, 255), false);
        Assert.Equal(1f, brake.X, 5);
        Assert.Equal(1f, brake.W);
        // lit_textured_damage_noHDR: basecolor 255 255 255 0 → alpha 0.
        Assert.Equal(0f, ModelLoader.Program15Scale(("cpv_distort_vtx_dc", "modulate", 255, 255, 255, 0), false).W);
        // modulate2x keeps the basecolor: 255 / 128.
        Assert.Equal(255f / 128f, ModelLoader.Program15Scale(("cpv_distort_vtx_dc", "modulate2x", 255, 255, 255, 255), false).X, 5);
        // ambient_body: the class's basecolor is the instance's paint (the engine's instance colour, / 128), so only the
        // texcombine factor remains.
        var body = ModelLoader.Program15Scale(("cpv_distort_vtx_dc", "modulate", 255, 255, 255, 255), true);
        Assert.Equal(128f / 255f, body.X, 5);
        Assert.Equal(1f, body.W);
    }

    [GameFact]
    public void Traffic_program_15_materials_are_marked()
    {
        // GU-125: `ambient_body`, `ambient_emissive_brakelight` (here its pre-body block) and `lit_textured_damage_noHDR`
        // run program 15; the shells' `emissive_headlight` (program 10) on the same texture keeps its own key.
        using var a = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(a);
        var m = loader.Load("vehicle/va_cop_a/va_cop_a.type");
        Assert.Equal(
            ["vehicle/va_cop_a/texture/va_cop_a.tex#ambient_body", "vehicle/va_cop_a/texture/va_cop_a.tex#vu15#prebody", "vehicle/va_cop_a/texture/va_undercar_1.tex#vu15"],
            m.Program15.Keys.Order(StringComparer.Ordinal).ToArray());
        Assert.Equal(new System.Numerics.Vector4(1, 1, 1, 0), m.Program15["vehicle/va_cop_a/texture/va_undercar_1.tex#vu15"]);
        Assert.Contains(m.Parts, p => p.MaterialTextures.Contains("vehicle/va_cop_a/texture/va_cop_a.tex"));
        // Every traffic shell's body is marked.
        foreach (var t in a.Entries.Select(e => e.Name.ToLowerInvariant()).Where(n => n.StartsWith("vehicle/va_") && n.EndsWith(".type")).Distinct())
        {
            var model = loader.Load(t);
            Assert.Equal(model.BaseColor.Count, model.Program15.Keys.Count(k => k.EndsWith("#ambient_body", StringComparison.Ordinal)));
        }
    }

    [Fact]
    public void Signature_runs_keep_the_mesh_order()
    {
        // GU-125: a .type mesh's materials draw in `.mesh` order, so parts split by signature keep their runs in order.
        string[] sig = ["blend", "opaque", "opaque", "blend"];
        var runs = ModelLoader.SignatureRuns(sig.Length, k => sig[k]);
        Assert.Equal([[0], [1, 2], [3]], runs);
        Assert.Empty(ModelLoader.SignatureRuns(0, _ => ""));
    }

    [GameFact]
    public void Traffic_pre_body_window_is_the_first_brake_block()
    {
        // GU-125: only `ambient_emissive_brakelight` is drawn before a shell's first `ambient_body` / `emissive_headlight`
        // without a basecolor of its own, on eight shells; `va_civic_sh`'s second block (after the body) is not.
        using var a = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(a);
        var found = new Dictionary<string, string[]>();
        foreach (var t in a.Entries.Select(e => e.Name.ToLowerInvariant()).Where(n => n.StartsWith("vehicle/va_") && n.EndsWith(".type")).Distinct())
        {
            var model = loader.Load(t);
            Assert.DoesNotContain(model.Warnings, w => w.Contains("GU-125"));
            if (model.PreBody.Count > 0) found[t.Split('/')[1]] = model.PreBody.ToArray();
            Assert.All(model.PreBody, k => Assert.True(model.Program15.ContainsKey(k)));
        }
        Assert.Equal(["va_civic_sh", "va_cop_a", "va_cop_s", "va_explorer_sh", "va_lifeguard_s", "va_taxi_a", "va_taxi_d", "va_taxi_s"],
            found.Keys.Order(StringComparer.Ordinal).ToArray());
        Assert.All(found.Values, keys => Assert.Single(keys));
        var civic = loader.Load("vehicle/va_civic_sh/va_civic_sh.type");
        output.WriteLine(string.Join(" | ", civic.Parts.Select(p => string.Join(",", p.MaterialTextures))));
        const string tex = "vehicle/va_civic_sh/texture/";
        var shell = civic.Parts.Where(p => p.MeshPath.EndsWith("vroot_civic_sh_LOD_Body_H.mesh")).Select(p => p.MaterialTextures.ToArray()).ToArray();
        Assert.Equal([[tex + "va_civic_share.tex#vu15#prebody"], [tex + "va_civic_share.tex#ambient_body", tex + "va_undercar_1.tex#vu15"], [tex + "va_civic_share.tex#vu15"]], shell);
        Assert.Equal(civic.Program15[tex + "va_civic_share.tex#vu15"], civic.Program15[tex + "va_civic_share.tex#vu15#prebody"]);
    }
}

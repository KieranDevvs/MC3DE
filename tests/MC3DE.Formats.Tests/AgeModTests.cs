using MC3DE.Formats.Models;

namespace MC3DE.Formats.Tests;

public class AgeModTests
{
    const string Sample = """
version: 1.10
verts: 4
normals: 1
colors: 1
tex1s: 4
tex2s: 0
tangents: 0
materials: 1
adjuncts: 4
primitives: 2
matrices: 1
reskins: 1

v 0 0 0
v 1 0 0
v 0 1 0
v 1 1 0
n 0 0 1
c 1 1 1 1
t1 0 0
t1 1 0
t1 0 1
t1 1 1

mtl lambert2SG {
	packets: 1
	primitives: 2
	textures: 1
	illum: diffuse
	ambient: 0 0 0
	diffuse: 0.5 0.5 0.5
	specular: 0 0 0
	texture: 0 "fx_noise"
	attributes: 0
}

packet 4 1 1 {
	adj 0 0 0 0 -1 0
	adj 1 0 0 1 -1 0
	adj 2 0 0 2 -1 0
	adj 3 0 0 3 -1 0
	str 4 0 1 2 3
	mtx 0
}

mtxv 4
mtxn 1
""";

    [Fact]
    public void Parses_header_material_and_strip()
    {
        var m = AgeMod.Parse(Sample);
        Assert.Equal(4, m.Positions.Count);
        var mat = Assert.Single(m.Materials);
        Assert.Equal("fx_noise", Assert.Single(mat.Textures));
        var pk = Assert.Single(mat.Packets);
        Assert.Equal(4, pk.Adjuncts.Count);
        Assert.Equal([(0, 1, 2), (2, 1, 3)], pk.Triangles);
    }

    [Fact]
    public void Every_extracted_mod_parses()
    {
        var dir = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets", "model");
        if (!Directory.Exists(dir)) return;
        foreach (var f in Directory.GetFiles(dir, "*.mod"))
        {
            var m = AgeMod.Parse(File.ReadAllText(f));
            Assert.True(m.Positions.Count > 0, f);
        }
    }
}

public class EdgeMeshTests
{
    [Fact]
    public void Parses_vertices_triangles_and_edges()
    {
        var m = EdgeMesh.Parse("version: 100 \nverts: 3 \ntris: 1 \nedges: 1 \noptimized: 1 \n\nv 0 0 0 0\nv 1 0 0 0\nv 0 1 0 0\ntri 0 1 2 \ne 0 1 0 0 \n");
        Assert.Equal(3, m.Vertices.Count);
        Assert.Equal((0, 1, 2), Assert.Single(m.Triangles));
        Assert.Equal((0, 1, 0, 0), Assert.Single(m.Edges));
        Assert.True(m.Optimized);
    }

    [Fact]
    public void Every_extracted_em_parses()
    {
        var dir = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets", "model");
        if (!Directory.Exists(dir)) return;
        foreach (var f in Directory.GetFiles(dir, "*.em"))
        {
            var m = EdgeMesh.Parse(File.ReadAllText(f));
            Assert.All(m.Edges, e => Assert.True(e.A < m.Vertices.Count && e.FaceA < m.Triangles.Count, f));
        }
    }
}

public class PropLoadTests
{
    [Fact]
    public void Single_prop_packs_load_their_mesh()
    {
        var archive = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "game", "ASSETS.DAT");
        if (!File.Exists(archive)) return;
        using var a = MC3DE.Formats.Archives.GameArchive.Open(archive);
        var loader = new ModelLoader(a);
        var m = loader.Load("resources/prop/atlanta_dawn_clear_a_prop_race_arch_01x.pck:prop");
        var part = Assert.Single(m.Parts);
        Assert.Equal(244, part.Mesh.Vertices.Count);
        Assert.All(part.MaterialTextures, t => Assert.NotNull(t));
        var layout = loader.Load("resources/prop/atlanta_dawn_clear_a_prop_autox_easy_uptown_r01.pck:prop");
        Assert.Equal(13, layout.Parts.Count);
        Assert.StartsWith("a_prop_autox_easy_uptown_r01a_x", layout.Parts[0].MeshPath);
    }
}

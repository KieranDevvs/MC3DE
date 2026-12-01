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

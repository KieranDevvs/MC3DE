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
    [Fact]
    public void Library_props_have_physics_archetypes()
    {
        var archive = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "game", "ASSETS.DAT");
        if (!File.Exists(archive)) return;
        using var a = MC3DE.Formats.Archives.GameArchive.Open(archive);
        var data = a.Read(a.Entries.First(e => e.Name.Equals("resources/prop/atlanta_midnight_clear_props.pck", StringComparison.OrdinalIgnoreCase)));
        var (archetypes, bodies) = MC3DE.Formats.Physics.PropPhysics.ReadLibrary(data);
        var trash = archetypes.Single(x => x.Name == "a_prop_trashcan_01x");
        Assert.Equal(50f, trash.Mass);
        Assert.Equal(18.71f, trash.Inertia.X, 0.01f);
        Assert.Equal(46, bodies.Count(b => archetypes[b.Archetype] == trash));
        Assert.All(bodies, b => Assert.Contains(b.Class, new[] { 9, 10, 19, 23 }));
        // Capsules: the bound's AABB half-height is half the cylinder length plus the radius.
        var pole = archetypes.Single(x => x.Name == "a_prop_stlt_02x");
        var cap = Assert.Single(pole.Shapes);
        Assert.Equal(1, cap.Type);
        Assert.Equal(0.15f, cap.Radius, 0.001f);
        Assert.Equal(7.0f, cap.Length, 0.01f);
        Assert.Equal(3.5f, cap.Local.M42, 0.001f);
        Assert.All(archetypes, x => Assert.NotEmpty(x.Shapes));
        // Trees stay put (kind 3, +0x92 == 1); street lights (kind 3, +0x92 == 0) can be knocked over.
        Assert.True(archetypes.Single(x => x.Name == "a_prop_alpha_tree_01x").StaysPut);
        Assert.False(pole.StaysPut);
        Assert.False(trash.StaysPut);
        Assert.Equal(2f, trash.GravityScale);
        // Body point: the trash can's bound has no CG flag, so it pivots at its base (its inertia 18.7 is about the
        // base); the table's flagged CG is at 0.6 m.
        Assert.Equal(System.Numerics.Vector3.Zero, trash.Offset);
        // The level lists a prop by its bound's sphere centre (+0x20): the trash can's is its box's centre.
        Assert.True(System.Numerics.Vector3.Distance((trash.BoundMin + trash.BoundMax) / 2, trash.Centre) < 0.001f);
        // Boxes carry one material id at +0x1A0: 14, `prop`, like the capsules.
        Assert.All(archetypes.SelectMany(x => x.Shapes).Where(x => x.Type == 2), x => Assert.Equal(14u, x.Material));
        Assert.Equal(0.6f, archetypes.Single(x => x.Name == "a_prop_table_01x").Offset.Y, 0.001f);
        // Contact elasticity override (+0x94): 0.2 on street lights, none on trees (−1) and kind-1 props.
        Assert.Equal(0.2f, pole.ContactElasticity!.Value, 0.0001f);
        Assert.Null(archetypes.Single(x => x.Name == "a_prop_alpha_tree_01x").ContactElasticity);
        Assert.Null(trash.ContactElasticity);
        // Activation scale K (threshold K · √mass): +0x90 on kind 3 (250 on the gas pump), DAT_006160A4 = 30 otherwise.
        Assert.Equal(250, archetypes.Single(x => x.Name == "a_prop_gaspump_01x").ActivationScale);
        Assert.All(archetypes.Where(x => x.Name != "a_prop_gaspump_01x"), x => Assert.Equal(30, x.ActivationScale));
        // Big props (bound wider than 0.8 on every axis, FUN_00389F38) query the active objects while frozen.
        Assert.True(archetypes.Single(x => x.Name == "a_prop_dumpster_01x").QueriesWhileFrozen);
        Assert.False(pole.QueriesWhileFrozen);
        Assert.Equal(43, archetypes.Count(x => x.QueriesWhileFrozen));
        // Damping: kind 1 has none (PHYS); Atlanta's damped archetypes are 13 kind-2 break parts (linearC 0.2,
        // angularC 0.1, angularV2 ~0.5).
        Assert.All(archetypes.Where(x => x.Kind == 1), x => Assert.Null(x.Damping));
        var damped = archetypes.Where(x => x.Damping is not null).ToList();
        Assert.Equal(13, damped.Count);
        Assert.All(damped, x => { Assert.Equal(2, x.Kind); Assert.Equal(0.2f, x.Damping!.LinearC!.Value.X, 0.001f); Assert.Null(x.Damping.LinearV2); });
        // San Diego's cone (kind 2, DAMP): linearC, linearV2, angularC and angularV2 present.
        var sd = a.Read(a.Entries.First(e => e.Name.Equals("resources/prop/sd_dawn_clear_props.pck", StringComparison.OrdinalIgnoreCase)));
        var cone = MC3DE.Formats.Physics.PropPhysics.ReadLibrary(sd).Archetypes.Single(x => x.Name == "s_prop_cone_01x");
        Assert.Equal(2, cone.Kind);
        var d = cone.Damping!;
        Assert.Equal(0.3f, d.LinearC!.Value.X, 0.0001f);
        Assert.Null(d.LinearV);
        Assert.Equal(0.3f, d.LinearV2!.Value.X, 0.0001f);
        Assert.Equal(0.3f, d.AngularC!.Value.X, 0.0001f);
        Assert.Null(d.AngularV);
        Assert.Equal(0.3f, d.AngularV2!.Value.X, 0.0001f);
    }
}

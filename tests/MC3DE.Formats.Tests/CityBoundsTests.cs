using MC3DE.Formats.Archives;
using MC3DE.Formats.Physics;

namespace MC3DE.Formats.Tests;

public class CityBoundsTests
{
    [GameFact]
    public void Atlanta_collision_mesh_reads_with_unit_normals_and_short_edges()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var bounds = CityBounds.Read(assets.Read(assets.Entries.First(e => e.Name == "resources/city/atlanta_bnd.pck")));
        var main = bounds.Single(b => b.Type == 9);
        Assert.Equal(25395, main.Vertices.Length);
        Assert.Equal(21617, main.Polygons.Length);
        Assert.All(main.Polygons, p => Assert.InRange(p.Normal.Length(), 0.99f, 1.01f));
        // With the triangle sentinel (4th index 0) handled, no triangle spans the city.
        int longTris = main.Triangles().Count(t =>
            System.Numerics.Vector3.Distance(main.Vertices[t.Item1], main.Vertices[t.Item2]) > 400 ||
            System.Numerics.Vector3.Distance(main.Vertices[t.Item2], main.Vertices[t.Item3]) > 400);
        Assert.True(longTris < 20, $"{longTris} triangles with edges over 400 m");
        // Polygon normals agree with the winding of A-B-C.
        int agree = 0, n = 0;
        foreach (var p in main.Polygons.Where((_, i) => i % 50 == 0))
        {
            var face = System.Numerics.Vector3.Normalize(System.Numerics.Vector3.Cross(main.Vertices[p.B] - main.Vertices[p.A], main.Vertices[p.C] - main.Vertices[p.A]));
            n++; if (MathF.Abs(System.Numerics.Vector3.Dot(face, p.Normal)) > 0.95f) agree++;
        }
        Assert.True(agree > n * 0.95, $"{agree}/{n} normals agree");
    }

    [GameFact]
    public void Atlanta_polygon_surfaces_index_the_physics_material_list()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var bounds = CityBounds.Read(assets.Read(assets.Entries.First(e => e.Name == "resources/city/atlanta_bnd.pck")));
        var main = bounds.Single(b => b.Type == 9);
        string[] names = System.Text.Encoding.ASCII.GetString(assets.Read(assets.Entries.First(e => e.Name == "physicslib/physicslist.txt")))
            .Split((char)10).Select(l => l.Trim()).Where(l => l.Length > 0).ToArray();
        Assert.Equal(15, main.Materials.Length);
        Assert.Equal([0u, 24, 25, 17, 1, 21, 8, 4, 22, 11, 2, 26, 18, 7, 9], main.Materials);
        // Walls stand up, roads lie flat: the low byte of the area word is the surface.
        float MeanUp(string name) => main.Polygons.Where(p => names[main.MaterialOf(p)] == name).Average(p => MathF.Abs(p.Normal.Y));
        Assert.True(MeanUp("wall") < 0.3f);
        Assert.True(MeanUp("road") > 0.95f);
    }

    [GameFact]
    public void Car_main_pack_holds_a_type3_hull_bound_up_to_the_roof()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new MC3DE.Formats.Models.ModelLoader(assets);
        var pkg = loader.Package("vp_350z_04.dat");
        var main = pkg.Entries.First(e => Path.GetFileName(e.Name).Equals("vp_350z_04.pck", StringComparison.OrdinalIgnoreCase));
        var bound = VehicleBound.Find(pkg.Read(main));
        Assert.NotNull(bound);
        Assert.Equal(3, bound!.Type);
        Assert.Equal(14, bound.Vertices.Length);
        Assert.Equal(14, bound.Polygons.Length);
        // Model space: from axle height to the tune's Size.y roof (1.304 m).
        Assert.InRange(bound.Vertices.Max(v => v.Y), 1.30f, 1.31f);
        Assert.InRange(bound.Vertices.Min(v => v.Y), 0.32f, 0.33f);
    }
}

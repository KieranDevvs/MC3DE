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
}

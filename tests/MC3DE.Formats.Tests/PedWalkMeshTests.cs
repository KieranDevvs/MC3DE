using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;

namespace MC3DE.Formats.Tests;

public class PedWalkMeshTests
{
    [GameFact]
    public void City_ped_packs_open_with_a_linked_walk_mesh()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var counts = new Dictionary<string, (int, int, int)>
        {
            ["sd"] = (2293, 1178, 2166), ["atlanta"] = (931, 491, 872), ["detroit"] = (2671, 1436, 2840), ["tokyo"] = (2015, 1084, 2064),
        };
        foreach (var (city, (nv, np, ne)) in counts)
        {
            var mesh = PedWalkMesh.Read(assets.Read(assets.Entries.First(e => e.Name == $"resources/city/{city}_peds.pck")));
            Assert.Equal((nv, np, ne), (mesh.Vertices.Count, mesh.Polygons.Count, mesh.Edges.Count));
            Assert.All(mesh.Polygons, p =>
            {
                Assert.InRange(p.Vertices.Count, 3, 8);
                Assert.All(p.Vertices, v => Assert.InRange(v, 0, nv - 1));
                Assert.Equal(1, p.Enabled);
                Assert.True(p.Count <= p.Cap);
            });
            // Every portal edge joins two vertices of the polygon that lists it, and its twin names the other side.
            for (int i = 0; i < mesh.Polygons.Count; i++)
                foreach (int e in mesh.Polygons[i].Edges)
                {
                    var edge = mesh.Edges[e];
                    Assert.Contains(edge.A, mesh.Polygons[i].Vertices);
                    Assert.Contains(edge.B, mesh.Polygons[i].Vertices);
                    var other = mesh.Polygons[edge.Polygon];
                    Assert.Contains(edge.A, other.Vertices);
                    Assert.Contains(edge.B, other.Vertices);
                }
        }
    }
}

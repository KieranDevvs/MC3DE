using System.Numerics;
using MC3DE.Formats.Models;

namespace MC3DE.Formats.Tests;

public class PckStripTests
{
    private static PckBatch Batch(Vector3[] p, bool[] adc) =>
        new(p, new Vector2[p.Length], Enumerable.Repeat(Vector4.One, p.Length).ToArray(),
            Enumerable.Repeat(Vector3.UnitZ, p.Length).ToArray(), new byte[p.Length], adc);

    [Fact]
    public void Adc_vertices_split_a_batch_into_separate_strips()
    {
        // Two quads (4-vertex strips) in one batch, each starting with two ADC vertices.
        Vector3[] p =
        [
            new(0, 0, 0), new(1, 0, 0), new(0, 1, 0), new(1, 1, 0),
            new(5, 0, 0), new(6, 0, 0), new(5, 1, 0), new(6, 1, 0),
        ];
        bool[] adc = [true, true, false, false, true, true, false, false];
        var tris = PckMesh.StripTriangles(Batch(p, adc)).ToList();
        Assert.Equal(4, tris.Count);                       // no bridging triangles between the quads
        Assert.All(tris, t => Assert.True((t.A < 4) == (t.C < 4) && (t.B < 4) == (t.C < 4)));
        Assert.Equal((0, 1, 2), tris[0]);                  // even position in strip: as-is
        Assert.Equal((2, 1, 3), tris[1]);                  // odd position: swapped to keep winding
        Assert.Equal((4, 5, 6), tris[2]);                  // the batch's parity (even start)
    }

    [Fact]
    public void Winding_parity_runs_from_the_batch_start()
    {
        // A one-vertex strip remnant shifts the second quad to an odd start: its triangles keep the batch's parity
        // (vu1.md "Back-face cull"), so the one ending at vertex 6 (even) is as-is and at 7 (odd) swapped.
        Vector3[] p =
        [
            new(0, 0, 0), new(1, 0, 0), new(0, 1, 0),
            new(5, 0, 0), new(6, 0, 0), new(5, 1, 0), new(6, 1, 0), new(7, 1, 0),
        ];
        bool[] adc = [true, true, false, true, true, false, false, false];
        var tris = PckMesh.StripTriangles(Batch(p, adc)).ToList();
        Assert.Equal([(0, 1, 2), (4, 3, 5), (4, 5, 6), (6, 5, 7)], tris);
    }
}

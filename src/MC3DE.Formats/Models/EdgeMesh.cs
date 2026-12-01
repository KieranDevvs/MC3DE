using System.Globalization;
using System.Numerics;

namespace MC3DE.Formats.Models;

/// <summary>
/// `model/*.em` shadow / bound volumes (parser FUN_0031B4C8; mod.md):
/// <code>version: 100  verts: n  tris: n  edges: n  optimized: 0|1   v x y z m ×n   tri i j k ×n   e a b c d ×n</code>
/// An edge joins vertices a, b and lies between triangles c and d.
/// </summary>
public sealed class EdgeMesh
{
    public List<Vector3> Vertices = [];
    /// <summary>The fourth value of each `v` line (0 in every shipped file; presumably a matrix index).</summary>
    public List<int> VertexMatrices = [];
    public List<(int A, int B, int C)> Triangles = [];
    public List<(int A, int B, int FaceA, int FaceB)> Edges = [];
    public bool Optimized;

    public static EdgeMesh Parse(string text)
    {
        var t = text.Split((char[])[' ', '\t', '\r', '\n'], StringSplitOptions.RemoveEmptyEntries);
        int p = 0;
        string Next() => p < t.Length ? t[p++] : throw new InvalidDataException("unexpected end of .em");
        int Int() => int.Parse(Next(), CultureInfo.InvariantCulture);
        float Float() => float.Parse(Next(), CultureInfo.InvariantCulture);
        void Expect(string k) { var w = Next(); if (w != k) throw new InvalidDataException($"expected '{k}', found '{w}'"); }
        Expect("version:"); Next();
        Expect("verts:"); int nv = Int();
        Expect("tris:"); int nt = Int();
        Expect("edges:"); int ne = Int();
        Expect("optimized:");
        var m = new EdgeMesh { Optimized = Int() != 0 };
        for (int i = 0; i < nv; i++) { Expect("v"); m.Vertices.Add(new(Float(), Float(), Float())); m.VertexMatrices.Add(Int()); }
        for (int i = 0; i < nt; i++)
        {
            Expect("tri");
            m.Triangles.Add((Int(), Int(), Int()));
        }
        for (int i = 0; i < ne; i++) { Expect("e"); m.Edges.Add((Int(), Int(), Int(), Int())); }
        return m;
    }
}

using System.Numerics;
using MC3DE.Formats.Text;

namespace MC3DE.Formats.Models;

/// <summary>A material group of a mesh: its index (resolved through the .type's shader list) and triangles.</summary>
/// <param name="Name">Name in the file, e.g. "#2"; the number indexes the .type shader list.</param>
/// <param name="Triangles">Vertex indices, three per triangle, into <see cref="Mesh.Vertices"/>.</param>
public sealed record MeshMaterial(string Name, int ShaderIndex, int[] Triangles);

/// <summary>An expanded vertex (pools already resolved).</summary>
/// <param name="Uv2">Second UV set (city V4-16 batches); equals <paramref name="Uv"/> when the mesh has none.</param>
/// <param name="Dent">The raw `V4-8` bytes at VU +128 (x, y, z, attribute byte), 0 when the batch has none: for car
/// carpaint batches the damage morph vector and its zone (low 4 bits of w; damage.md "Deformation").</param>
public record struct MeshVertex(Vector3 Position, Vector3 Normal, Vector4 Colour, Vector2 Uv, Vector2 Uv2 = default, Vector4 Dent = default);

/// <summary>
/// A .mesh: text format with attribute pools and per-vertex pool indices.
/// <code>
/// { Skinned 0  PosSkin 0
///   Pos n { x y z ... }   Nrm n { x y z ... }   Cpv n { r g b a ... }   Tex0 n { u v ... }   Tex1 n { ... }
///   Adj n { P i N i C0 i T0 i ... }      one entry per vertex
///   Mtl n { { Name "#k" Priority p Prim m { { Type TRISTRIP Priority p Idx c { ... } } ... } } ... }
///   Offset 0 }
/// </code>
/// </summary>
public sealed class Mesh
{
    public required IReadOnlyList<MeshVertex> Vertices { get; init; }
    public required IReadOnlyList<MeshMaterial> Materials { get; init; }

    /// <summary>The vertices this mesh repeats with other colours (a city mesh's baked light sets), or null.
    /// Exporters may share every stream but the colours.</summary>
    public IReadOnlyList<MeshVertex>? Geometry { get; init; }

    public static Mesh Read(byte[] data) => Read(AgeText.Parse(data));

    public static Mesh Read(AgeBlock file)
    {
        var top = file.Reader();
        var body = top.Block().Reader();

        Vector3[] pos = [], nrm = [];
        Vector4[] cpv = [];
        Vector2[] tex0 = [];
        var vertices = new List<MeshVertex>();
        var materials = new List<MeshMaterial>();

        while (!body.AtEnd)
        {
            string key = body.Token();
            switch (key)
            {
                case "Skinned" or "PosSkin" or "Offset" or "Tex1":
                    int n = body.Int();
                    if (key is "Skinned" && n != 0) throw new NotSupportedException("Skinned meshes are not supported yet.");
                    body.SkipBlockIfPresent();
                    break;
                case "Pos": pos = ReadVec3(body); break;
                case "Nrm": nrm = ReadVec3(body); break;
                case "Cpv": cpv = ReadPool(body, 4, v => new Vector4(v[0], v[1], v[2], v[3])); break;
                case "Tex0": tex0 = ReadPool(body, 2, v => new Vector2(v[0], v[1])); break;
                case "Adj": vertices = ReadVertices(body, pos, nrm, cpv, tex0); break;
                case "Mtl": materials = ReadMaterials(body); break;
                default: throw new InvalidDataException($"Unknown mesh section '{key}'.");
            }
        }

        foreach (var m in materials)
            if (m.Triangles.Any(i => i >= vertices.Count))
                throw new InvalidDataException($"Material {m.Name} references a vertex out of range.");
        return new Mesh { Vertices = vertices, Materials = materials };
    }

    private static Vector3[] ReadVec3(AgeReader r) => ReadPool(r, 3, v => new Vector3(v[0], v[1], v[2]));

    private static T[] ReadPool<T>(AgeReader r, int width, Func<float[], T> make)
    {
        int count = r.Int();
        if (count == 0) { r.SkipBlockIfPresent(); return []; }
        var b = r.Block().Reader();
        var result = new T[count];
        var tmp = new float[width];
        for (int i = 0; i < count; i++)
        {
            for (int k = 0; k < width; k++) tmp[k] = b.Float();
            result[i] = make(tmp);
        }
        return result;
    }

    private static List<MeshVertex> ReadVertices(AgeReader r, Vector3[] pos, Vector3[] nrm, Vector4[] cpv, Vector2[] tex0)
    {
        int count = r.Int();
        var list = new List<MeshVertex>(count);
        if (count == 0) { r.SkipBlockIfPresent(); return list; }
        var b = r.Block().Reader();
        MeshVertex? current = null;
        while (!b.AtEnd)
        {
            string field = b.Token();
            int index = b.Int();
            if (field == "P")
            {
                if (current is { } done) list.Add(done);
                current = new MeshVertex(pos[index], Vector3.UnitY, Vector4.One, Vector2.Zero);
                continue;
            }
            if (current is not { } v) throw new InvalidDataException("Vertex field before P.");
            current = field switch
            {
                "N" => v with { Normal = nrm[index] },
                "C0" => v with { Colour = cpv[index] },
                "T0" => v with { Uv = tex0[index] },
                _ => v, // other channels (T1, C1) are ignored for now
            };
        }
        if (current is { } last) list.Add(last);
        if (list.Count != count) throw new InvalidDataException($"Adj declares {count} vertices but has {list.Count}.");
        return list;
    }

    private static List<MeshMaterial> ReadMaterials(AgeReader r)
    {
        int count = r.Int();
        var result = new List<MeshMaterial>(count);
        if (count == 0) { r.SkipBlockIfPresent(); return result; }
        var list = r.Block().Reader();
        for (int i = 0; i < count; i++)
        {
            var m = list.Block().Reader();
            string name = "";
            var tris = new List<int>();
            while (!m.AtEnd)
            {
                string key = m.Token();
                switch (key)
                {
                    case "Name": name = m.Token(); break;
                    case "Priority": m.Int(); break;
                    case "Prim":
                        int primCount = m.Int();
                        if (primCount == 0) { m.SkipBlockIfPresent(); break; }
                        var prims = m.Block().Reader();
                        for (int p = 0; p < primCount; p++) ReadPrim(prims.Block().Reader(), tris);
                        break;
                    default: throw new InvalidDataException($"Unknown material field '{key}'.");
                }
            }
            int shader = name.StartsWith('#') && int.TryParse(name.AsSpan(1), out var s) ? s : i;
            result.Add(new MeshMaterial(name, shader, [.. tris]));
        }
        return result;
    }

    private static void ReadPrim(AgeReader p, List<int> tris)
    {
        string type = "TRISTRIP";
        int[] idx = [];
        while (!p.AtEnd)
        {
            string key = p.Token();
            switch (key)
            {
                case "Type": type = p.Token(); break;
                case "Priority": p.Int(); break;
                case "Idx":
                    int n = p.Int();
                    idx = new int[n];
                    if (n == 0) { p.SkipBlockIfPresent(); break; }
                    var b = p.Block().Reader();
                    for (int i = 0; i < n; i++) idx[i] = b.Int();
                    break;
                default: throw new InvalidDataException($"Unknown primitive field '{key}'.");
            }
        }

        switch (type)
        {
            case "TRISTRIP":
            case "TRISTRIP2":
                // TRISTRIP2 is a strip whose first triangle has the opposite winding (traced, models.md: the
                // packer FUN_00558DC0 places type 3 at even and type 4 at odd vertex offsets of a VU batch, whose
                // cull parity runs from the batch start; FUN_00558280 converts [a, b, c, ...] <-> [a, a, b, c, ...]).
                int flip = type == "TRISTRIP2" ? 1 : 0;
                for (int i = 2; i < idx.Length; i++)
                {
                    int a = idx[i - 2], b = idx[i - 1], c = idx[i];
                    if (a == b || b == c || a == c) continue; // degenerate joins between strips
                    if (((i + flip) & 1) == 0) tris.AddRange([a, b, c]);
                    else tris.AddRange([b, a, c]);
                }
                break;
            case "TRILIST":
                tris.AddRange(idx);
                break;
            default:
                throw new NotSupportedException($"Primitive type {type} is not supported.");
        }
    }
}

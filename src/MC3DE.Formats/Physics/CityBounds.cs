using System.Buffers.Binary;
using System.Numerics;

namespace MC3DE.Formats.Physics;

/// <summary>A collision polygon: a quad, or a triangle when the 4th index is 0, with its unit normal.</summary>
public readonly record struct BoundPolygon(Vector3 Normal, float Area, ushort A, ushort B, ushort C, ushort D, ushort[] Neighbours, byte Material)
{
    /// <summary>Index 0 in the 4th slot means "no 4th vertex" (9,727 of Atlanta's polygons; normals agree with A-B-C).</summary>
    public bool IsTriangle => D == 0;
}

/// <summary>A polygon-soup collision bound (bound types 9 and 10 in the city boundary file).</summary>
/// <param name="Materials">The bound's material list (+0x70): global ids into <c>physicslib/physicslist.txt</c>,
/// indexed by <see cref="BoundPolygon.Material"/>.</param>
public sealed record BoundGeometry(int Type, Vector3 Min, Vector3 Max, Vector3[] Vertices, BoundPolygon[] Polygons, uint[] Materials)
{
    /// <summary>Global material id of a polygon (index into physicslist.txt).</summary>
    public uint MaterialOf(BoundPolygon p) => p.Material < Materials.Length ? Materials[p.Material] : 0;

    /// <summary>Triangles grouped by global material id.</summary>
    public IEnumerable<IGrouping<uint, (int, int, int)>> TrianglesByMaterial() =>
        Polygons.SelectMany(p => Triangles(p).Select(t => (MaterialOf(p), t))).GroupBy(x => x.Item1, x => x.t);

    private static IEnumerable<(int, int, int)> Triangles(BoundPolygon p)
    {
        int[] v = [p.A, p.B, p.C, p.D];
        foreach (var (i, j, k) in p.IsTriangle ? new[] { (0, 1, 2) } : new[] { (0, 1, 2), (0, 2, 3) })
            if (v[i] != v[j] && v[j] != v[k] && v[i] != v[k]) yield return (v[i], v[j], v[k]);
    }

    /// <summary>Triangle indices (quads split along A-C), skipping degenerate triangles.</summary>
    public IEnumerable<(int, int, int)> Triangles()
    {
        foreach (var p in Polygons)
        {
            int[] v = [p.A, p.B, p.C, p.D];
            foreach (var (i, j, k) in p.IsTriangle ? new[] { (0, 1, 2) } : new[] { (0, 1, 2), (0, 2, 3) })
                if (v[i] != v[j] && v[j] != v[k] && v[i] != v[k]) yield return (v[i], v[j], v[k]);
        }
    }
}

/// <summary>
/// City boundary file (<c>resources/city/&lt;city&gt;_bnd.pck</c>, Pck version 9, root fixup FUN_002C2988).
/// <code>
/// root  +0x00 u32 vertex count, +0x04 polygon count (of the main bound), +0x0C -> level
/// level +0x00 -> instance, +0x04 -> instance, +0x08 -> instance[0x40] array, +0x0C count, +0x10 -> bound collection
/// instance (0x40, vtable 0x6344D8 at runtime) +0x04 -> archetype; archetype +0x0C -> bound
/// bound +0x04 u8 type (switch FUN_0046CB28), +0x08 AABB min, +0x14 max, +0x4C vertex count, +0x50 polygon count,
///       +0x68 -> f32[3] vertices, +0x6C -> polygons (32 bytes), +0x70 -> u32 material list (global ids into
///       physicslib/physicslist.txt)
/// polygon: f32 normal[3], f32 area whose low byte is the material index into the bound's list, u16 vertex[4]
///          (triangle when vertex[3] == 0), u16 neighbour[4] (0xFFFF = none)
/// </code>
/// Atlanta: a type-9 bound with 25,395 vertices / 21,617 polygons covering the whole city, plus a small type-10 bound.
/// </summary>
public static class CityBounds
{
    public static IReadOnlyList<BoundGeometry> Read(byte[] data)
    {
        if (data.Length < 0x90 || U32(data, 4) != 9) throw new InvalidDataException("Not a city boundary file (version 9).");
        uint baseAddr = U32(data, 0) - 0x80;
        int Reb(uint p) => p == 0 ? -1 : (int)(p - baseAddr);
        int level = Reb(U32(data, 0x80 + 0x0C));
        if (level < 0) return [];

        var instances = new List<int>();
        for (int k = 0; k < 2; k++) if (Reb(U32(data, level + 4 * k)) is >= 0 and var i) instances.Add(i);
        int array = Reb(U32(data, level + 8)), count = (int)U32(data, level + 0x0C);
        for (int k = 0; array >= 0 && k < count; k++) instances.Add(array + 0x40 * k);

        var bounds = new List<BoundGeometry>();
        var seen = new HashSet<int>();
        foreach (int inst in instances)
        {
            int arch = Reb(U32(data, inst + 4));
            int bound = arch < 0 ? -1 : Reb(U32(data, arch + 0x0C));
            if (bound < 0 || !seen.Add(bound)) continue;
            if (data[bound + 4] is not (9 or 10)) continue;   // other bound types (spheres, boxes, composites) not seen in cities yet
            if (ReadGeometry(data, bound, Reb) is { } g) bounds.Add(g);
        }
        return bounds;
    }

    /// <summary>A polygon bound (types 3, 9, 10 share the layout) at <paramref name="bound"/>.</summary>
    public static BoundGeometry? ReadGeometry(byte[] data, int bound, Func<uint, int> Reb)
    {
        {
            int type = data[bound + 4];
            int nv = (int)U32(data, bound + 0x4C), np = (int)U32(data, bound + 0x50);
            int vp = Reb(U32(data, bound + 0x68)), pp = Reb(U32(data, bound + 0x6C));
            if (vp < 0 || pp < 0 || vp + nv * 12 > data.Length || pp + np * 32 > data.Length) return null;
            var vertices = new Vector3[nv];
            for (int i = 0; i < nv; i++) vertices[i] = V3(data, vp + 12 * i);
            var polygons = new BoundPolygon[np];
            for (int i = 0; i < np; i++)
            {
                int o = pp + 32 * i;
                ushort S(int k) => BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(o + 16 + 2 * k));
                polygons[i] = new BoundPolygon(V3(data, o), BitConverter.ToSingle(data, o + 12), S(0), S(1), S(2), S(3), [S(4), S(5), S(6), S(7)], data[o + 12]);
            }
            // The list length is not stored with it (+0x74 is 0x18 in both Atlanta bounds while the lists hold 15 and
            // 13 ids); the polygons' largest index bounds it.
            int mp = Reb(U32(data, bound + 0x70));
            int nm = polygons.Length == 0 ? 0 : polygons.Max(p => p.Material) + 1;
            var materials = new uint[mp < 0 || mp + 4 * nm > data.Length ? 0 : nm];
            for (int i = 0; i < materials.Length; i++) materials[i] = U32(data, mp + 4 * i);
            return new BoundGeometry(type, V3(data, bound + 8), V3(data, bound + 0x14), vertices, polygons, materials);
        }
    }

    private static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
    private static Vector3 V3(byte[] d, int o) => new(BitConverter.ToSingle(d, o), BitConverter.ToSingle(d, o + 4), BitConverter.ToSingle(d, o + 8));
}

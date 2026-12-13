using System.Buffers.Binary;
using System.Numerics;

namespace MC3DE.Formats.Models;

/// <summary>A walk-mesh polygon (0x28 bytes): up to eight vertex indices (+0x00), up to eight portal-edge indices
/// (+0x10, count +0x21), the vertex count (+0x20), the kind (+0x22; the spawner FUN_00469750 skips kinds 1..3 through
/// FUN_00469CA0), the enabled byte (+0x23) and an unidentified f32 (+0x24).</summary>
public sealed record PedWalkPolygon(IReadOnlyList<int> Vertices, IReadOnlyList<int> Edges, byte Kind, byte Enabled,
    float Unknown24, byte Count, byte Cap, byte Limit);

/// <summary>A portal edge (6 bytes): the shared vertices and the polygon across it (the one that does not list it);
/// each shared edge is stored twice, once from each side.</summary>
public sealed record PedWalkEdge(int A, int B, int Polygon);

/// <summary>
/// The pedestrians' walk mesh: the root of <c>resources/city/&lt;city&gt;_peds.pck</c> (peds.md "Walk mesh").
/// +0x00 → vertices (vec3, u16 count +0x04), +0x08 → polygons (u16 count +0x0C), +0x10 → portal edges (u16 count
/// +0x14), +0x1C → per-polygon bytes { count, cap, limit } (u16 count +0x20). The spawner draws a point in a polygon
/// with FUN_005A0710 (vertex 0, then for each further vertex a lerp towards it by rand / 32768) and spawns there while
/// count &lt; cap.
/// </summary>
public sealed record PedWalkMesh(IReadOnlyList<Vector3> Vertices, IReadOnlyList<PedWalkPolygon> Polygons,
    IReadOnlyList<PedWalkEdge> Edges)
{
    public static PedWalkMesh Read(byte[] pck)
    {
        uint b = BinaryPrimitives.ReadUInt32LittleEndian(pck);
        int Ptr(int at) => (int)(BinaryPrimitives.ReadUInt32LittleEndian(pck.AsSpan(at)) - b) + 0x80;
        int U16(int at) => BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(at));
        float F(int at) => BinaryPrimitives.ReadSingleLittleEndian(pck.AsSpan(at));
        const int root = 0x80;
        int vo = Ptr(root), po = Ptr(root + 8), eo = Ptr(root + 0x10), to = Ptr(root + 0x1C);
        var vertices = Enumerable.Range(0, U16(root + 4)).Select(i => new Vector3(F(vo + 12 * i), F(vo + 12 * i + 4), F(vo + 12 * i + 8))).ToList();
        var edges = Enumerable.Range(0, U16(root + 0x14)).Select(i => new PedWalkEdge(U16(eo + 6 * i), U16(eo + 6 * i + 2), U16(eo + 6 * i + 4))).ToList();
        var polygons = Enumerable.Range(0, U16(root + 0x0C)).Select(i =>
        {
            int p = po + 0x28 * i, t = to + 3 * i;
            return new PedWalkPolygon(
                Enumerable.Range(0, pck[p + 0x20]).Select(k => U16(p + 2 * k)).ToList(),
                Enumerable.Range(0, pck[p + 0x21]).Select(k => U16(p + 0x10 + 2 * k)).ToList(),
                pck[p + 0x22], pck[p + 0x23], F(p + 0x24), pck[t], pck[t + 1], pck[t + 2]);
        }).ToList();
        return new PedWalkMesh(vertices, polygons, edges);
    }
}

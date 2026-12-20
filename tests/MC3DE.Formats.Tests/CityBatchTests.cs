using System.Numerics;
using MC3DE.Formats.Models;

namespace MC3DE.Formats.Tests;

/// <summary>City batches and baked light sets, on hand-made meshes (no game data).</summary>
public class CityBatchTests
{
    private const uint Base = 0x1000;       // the address offset 0 was loaded at
    private const int Vu = 0x9E;            // the batch header's VU address

    private static uint Unpack(int vn, int vl, int at, int n, bool mask = false)
        => 0x60000000u | (mask ? 0x10000000u : 0) | (uint)(((vn - 1) << 2 | vl) << 24) | (uint)(n << 16) | (uint)(Vu + at);

    private static void Pad(List<byte> b) { while (b.Count % 4 != 0) b.Add(0); }

    private sealed class Vif
    {
        public readonly List<byte> Bytes = [];
        public Vif Word(params uint[] words) { foreach (var w in words) Bytes.AddRange(BitConverter.GetBytes(w)); return this; }
        public Vif Shorts(params int[] v) { foreach (var x in v) Bytes.AddRange(BitConverter.GetBytes((short)x)); Pad(Bytes); return this; }
        public Vif Chars(params int[] v) { foreach (var x in v) Bytes.Add((byte)(sbyte)x); Pad(Bytes); return this; }
    }

    /// <summary>One material, one packet: header 0x80, the tables behind it, the VIF stream at 0x200.</summary>
    private static PckMesh Read(Vif vif, byte[][]? lightSets = null)
    {
        while (vif.Bytes.Count % 16 != 0) vif.Bytes.Add(0);
        var d = new byte[0x200 + vif.Bytes.Count];
        void U(int at, uint v) => BitConverter.GetBytes(v).CopyTo(d, at);
        uint P(int at) => Base + (uint)at;
        U(0x88, 1u | (uint)(lightSets?.Length ?? 0) << 16);
        U(0x8C, P(0xA0)); U(0x90, P(0xA8)); U(0x94, P(0xC0));
        U(0xA0, 5);
        U(0xA8, P(0xB0)); U(0xAC, 1);
        U(0xB0, P(0x200)); U(0xB4, (uint)(vif.Bytes.Count / 16));
        for (int s = 0; s < (lightSets?.Length ?? 0); s++)
        {
            int set = 0x100 + s * 0x40;
            U(0xC0 + 4 * s, P(set));
            U(set, P(set + 8)); U(set + 4, P(set + 0x10));
            U(set + 8, 1); U(set + 0xC, (uint)lightSets![s].Length);
            U(set + 0x10, P(set + 0x14));
            lightSets[s].CopyTo(d, set + 0x14);
        }
        vif.Bytes.CopyTo(d, 0x200);
        return PckMesh.ReadAt(d, 0x80, Base);
    }

    private static Vif Header(int n) => new Vif().Word(Unpack(1, 0, 0, 2) | 0x4000, BitConverter.SingleToUInt32Bits(1f), (uint)n);

    /// <summary>Four positions as 16-bit vectors, then the batch's MSCAL.</summary>
    private static Vif Finish(Vif v)
        => v.Word(Unpack(3, 1, 98, 4)).Shorts(0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0).Word(0x14000000);

    [Fact]
    public void Delta_uvs_in_several_runs_join_by_address()
    {
        var v = Header(4)
            .Word(0x05000002, 0x30000000, 4096, 8192, 0, 0)         // STMOD difference, STROW
            .Word(Unpack(2, 2, 50, 2)).Chars(0, 0, 100, -100)
            .Word(0x30000000, unchecked((uint)-4096), 0, 0, 0)
            .Word(Unpack(2, 2, 52, 2)).Chars(0, 4, 2, 4)
            .Word(0x05000000);
        var b = Assert.Single(Assert.Single(Read(Finish(v)).Materials).Batches);
        var unit = b.Uvs[0].X / 4096;
        Assert.NotEqual(0, unit);
        Assert.Equal([new(4096, 8192), new(4196, 8092), new(-4096, 4), new(-4094, 8)], b.Uvs.Select(u => new Vector2(MathF.Round(u.X / unit), MathF.Round(u.Y / unit))));
        Assert.Null(b.Light);
    }

    [Fact]
    public void A_masked_normal_stream_shares_one_light_index()
    {
        var v = Header(4)
            .Word(0x20000000, 0x40404040, 0x30000000, 0, 0, 0, 115)  // STMASK: W from the row
            .Word(Unpack(3, 2, 2, 4, mask: true)).Chars(1, 126, 0, 1, 126, 0, 0, 126, 0, 0, 126, 0)
            .Word(Unpack(2, 1, 50, 4)).Shorts(0, 0, 0, 0, 0, 0, 0, 0);
        var b = Assert.Single(Assert.Single(Read(Finish(v)).Materials).Batches);
        Assert.Equal(new byte[] { 115, 115, 115, 115 }, b.Light);
        Assert.Equal([true, true, false, false], b.Adc);
        Assert.Equal(1, b.Normals[0].Y, 3);
    }

    [Fact]
    public void A_light_set_colours_the_vertices_of_its_placement()
    {
        var table = Enumerable.Range(0, 256).Select(i => new Vector4(i, 0, 0, 1)).ToArray();
        Vif Body() => Finish(Header(4).Word(Unpack(2, 1, 50, 4)).Shorts(1, 0, 1, 0, 0, 0, 0, 0));
        var mesh = Read(Body(), [[1, 2, 3, 4], [5, 6, 7, 200]]);
        Assert.Equal(2, mesh.LightSets.Count);
        Assert.Equal([1f, 2, 3, 4], mesh.ToMesh(table).Vertices.Select(v => v.Colour.X));
        Assert.Equal([5f, 6, 7, 200], mesh.ToMesh(table, 1).Vertices.Select(v => v.Colour.X));
        // A set past the table, or one that does not fit the geometry: the batch's own (white) colour.
        Assert.All(mesh.ToMesh(table, 2).Vertices, v => Assert.Equal(1, v.Colour.X));
        Assert.Empty(Read(Body(), [[1, 2, 3]]).LightSets);
    }
}

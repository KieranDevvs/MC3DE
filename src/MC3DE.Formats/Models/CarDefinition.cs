using System.Buffers.Binary;

namespace MC3DE.Formats.Models;

/// <summary>
/// Helpers for the car definition (vp_x.pck): a serialised C++ object graph. Each object starts with its
/// vtable address in the game's memory (0x007xxxxx), which identifies its type. See docs/formats/car-definition.md.
/// </summary>
public static class CarDefinition
{
    /// <summary>Vtable of the compiled mesh class (embedded mesh headers).</summary>
    public const uint MeshVtable = 0x007A0F98;

    /// <summary>
    /// Finds the car record's three LOD descriptor pointers (rebased to file offsets). They are followed by four
    /// switch distances, the last always 9999.0; found around offset 0x3B80 in every car sampled.
    /// </summary>
    public static int[]? FindLodDescriptors(byte[] data)
    {
        if (data.Length < 0x100) return null;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length;
        for (int o = 0x80; o + 0x20 <= data.Length; o += 16)
        {
            if (BitConverter.ToSingle(data, o + 0x1C) != 9999f) continue;
            uint a = U32(data, o), b = U32(data, o + 4), c = U32(data, o + 8);
            if (Valid(a) && Valid(b) && Valid(c))
                return [(int)(a - baseAddr + 0x80), (int)(b - baseAddr + 0x80), (int)(c - baseAddr + 0x80)];
        }
        return null;
    }

    /// <summary>
    /// Wheel centres in car space (metres), from the named records "axle0".."axle3" (left front, right front,
    /// left rear, right rear; car faces -Z, left is -X). Each record's position is the three floats stored
    /// 12 bytes before the record's name pointer. Returns fewer entries for bikes or if not found.
    /// </summary>
    public static IReadOnlyList<System.Numerics.Vector3> FindWheelPositions(byte[] data)
    {
        if (data.Length < 0x100) return [];
        uint baseAddr = U32(data, 0);
        var result = new List<System.Numerics.Vector3>();
        for (int k = 0; k < 4; k++)
        {
            byte[] name = System.Text.Encoding.ASCII.GetBytes($"axle{k}\0");
            int at = data.AsSpan().IndexOf(name);
            if (at < 0) break;
            uint ptr = (uint)(at - 0x80) + baseAddr;
            int found = -1;
            for (int o = 0x80 + 12; o + 4 <= data.Length; o += 4)
                if (U32(data, o) == ptr) { found = o; break; }
            if (found < 0) break;
            var p = new System.Numerics.Vector3(
                BitConverter.ToSingle(data, found - 12), BitConverter.ToSingle(data, found - 8), BitConverter.ToSingle(data, found - 4));
            if (!float.IsFinite(p.X) || p.Length() > 5) break;
            result.Add(p);
        }
        return result.Count == 4 ? result : FindWheelBlock(data);
    }

    /// <summary>
    /// Fallback for cars without "axleN" names: the wheel block is four (x, y, z) triplets 28 bytes apart,
    /// ordered left/right front then left/right rear (x mirrored per axle, equal heights, axles at -Z and +Z).
    /// </summary>
    private static IReadOnlyList<System.Numerics.Vector3> FindWheelBlock(byte[] data)
    {
        System.Numerics.Vector3 At(int o) => new(BitConverter.ToSingle(data, o), BitConverter.ToSingle(data, o + 4), BitConverter.ToSingle(data, o + 8));
        for (int o = 0x80; o + 3 * 28 + 12 <= data.Length; o += 4)
        {
            var w = new[] { At(o), At(o + 28), At(o + 56), At(o + 84) };
            bool ok = w.All(v => float.IsFinite(v.X) && v.Y is > 0.12f and < 0.7f && Math.Abs(v.X) is > 0.4f and < 1.2f)
                      && w[0].X < 0 && w[1].X > 0 && w[2].X < 0 && w[3].X > 0
                      && Math.Abs(w[0].X + w[1].X) < 0.02f && Math.Abs(w[2].X + w[3].X) < 0.02f
                      && Math.Abs(w[0].Z - w[1].Z) < 0.02f && Math.Abs(w[2].Z - w[3].Z) < 0.02f
                      && w[0].Z < -0.5f && w[2].Z > 0.5f
                      && Math.Abs(w[0].Y - w[2].Y) < 0.1f;
            if (ok) return w;
        }
        return [];
    }

    private static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
}

using System.Buffers.Binary;

namespace MC3DE.Formats.Physics;

/// <summary>
/// A car's collision bound in its main pack (vp_x.dat → vp_x.pck): a type-3 polygon bound (tag 0x7AE4B0, shifted
/// by the pack's packer build as in VehicleAudio.TagDeltas: 0x7AF7B8 in the vp_d_x packs), with the city bounds' layout (CityBounds.ReadGeometry):
/// e.g. the 350Z's and the Charger's are 14-vertex, 14-face hull from axle height (y 0.3) to the roof, in model space.
/// Found by its tag (the pack holds two identical copies); the pointer path the game uses (owner → +0x18 → +4 →
/// +0xC, FUN_0025D950) is resolved at runtime, not in the pack.
/// </summary>
public static class VehicleBound
{
    public static readonly uint[] Tags = Vehicles.VehicleAudio.TagDeltas.Select(d => 0x007AE4B0u + d).ToArray();

    /// <summary>The bound's bounding radius (+0x38, city.md "Prop physics"), or null.</summary>
    public static float? Radius(byte[] data)
    {
        int o = Offset(data);
        return o < 0 ? null : BitConverter.ToSingle(data, o + 0x38);
    }

    /// <summary>The bound's centroid (+0x20..+0x28) when its byte +6 is set, else null: FUN_0046BD48 places a
    /// bound-centred draw (the Shield's bubble, abilities.md) there, else at the matrix position.</summary>
    public static float[]? Centroid(byte[] data)
    {
        int o = Offset(data);
        if (o < 0 || data[o + 6] == 0) return null;
        return [BitConverter.ToSingle(data, o + 0x20), BitConverter.ToSingle(data, o + 0x24), BitConverter.ToSingle(data, o + 0x28)];
    }

    private static int Offset(byte[] data)
    {
        if (data.Length < 0x100) return -1;
        uint baseAddr = BinaryPrimitives.ReadUInt32LittleEndian(data) - 0x80;
        int Reb(uint p) => p == 0 || p < baseAddr || p - baseAddr >= data.Length ? -1 : (int)(p - baseAddr);
        for (int o = 0x80; o + 0x80 <= data.Length; o += 4)
        {
            uint w = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o));
            if (!Tags.Contains(w) || data[o + 4] != 3) continue;
            if (CityBounds.ReadGeometry(data, o, Reb) is { Vertices.Length: > 3 }) return o;
        }
        return -1;
    }

    public static BoundGeometry? Find(byte[] data)
    {
        if (data.Length < 0x100) return null;
        uint baseAddr = BinaryPrimitives.ReadUInt32LittleEndian(data) - 0x80;
        int Reb(uint p) => p == 0 || p < baseAddr || p - baseAddr >= data.Length ? -1 : (int)(p - baseAddr);
        for (int o = 0x80; o + 0x80 <= data.Length; o += 4)
        {
            uint w = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o));
            if (!Tags.Contains(w) || data[o + 4] != 3) continue;
            if (CityBounds.ReadGeometry(data, o, Reb) is { Vertices.Length: > 3 } g) return g;
        }
        return null;
    }
}

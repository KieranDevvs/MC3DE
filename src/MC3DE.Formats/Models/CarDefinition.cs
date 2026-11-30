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

    private static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
}

using System.Buffers.Binary;

namespace MC3DE.Formats.Models;

/// <summary>
/// The skinned pedestrian meshes in `resources/city/&lt;city&gt;_peds.pck` (F-21, peds.md). Each mesh container is
/// { type word, 0x116, u32 batch count, → u16 batch shader table, → list of { → batch, u16, u16 } } (the riders'
/// container with 0x116 for 0x122; the type word differs per pack), owned by a 0xC0-byte record (+0x9C). A batch is
/// { → batch + 0x10, u16 qword count, … } followed by the riders' MSCAL 8 packet chain (<see cref="RiderModel"/>),
/// whose header is S-32 ×2 here. Every city ships 12 meshes: four bodies × three detail levels.
/// </summary>
public sealed class PedModel
{
    public const uint ContainerWord = 0x116;

    public required int Offset { get; init; }
    public required IReadOnlyList<IReadOnlyList<RiderPacket>> Batches { get; init; }
    public required IReadOnlyList<int> BatchShaders { get; init; }

    public int VertexCount => Batches.Sum(b => b.Sum(p => p.Vertices.Length));
    public int TriangleCount => Batches.Sum(b => b.Sum(p => p.Triangles().Count()));

    /// <summary>All mesh containers in a pedestrian pack, in file order.</summary>
    public static IReadOnlyList<PedModel> ReadAll(byte[] pck)
    {
        long bias = (long)U32(pck, 0) - 0x80;
        int? Ptr(int at)
        {
            long t = U32(pck, at) - bias;
            return t >= 0x80 && t + 16 <= pck.Length ? (int)t : null;
        }
        bool IsBatch(int at) => Ptr(at) == at + 0x10;

        var models = new List<PedModel>();
        for (int o = 0x80; o + 0x14 <= pck.Length; o += 4)
        {
            if (U32(pck, o + 4) != ContainerWord) continue;
            uint count = U32(pck, o + 8);
            if (count is 0 or > 16 || Ptr(o + 0x0C) is not int table || Ptr(o + 0x10) is not int list) continue;
            if (list + count * 8 > pck.Length) continue;
            var batches = new List<IReadOnlyList<RiderPacket>>();
            var shaders = new List<int>();
            bool ok = true;
            for (int i = 0; i < count && ok; i++)
            {
                if (Ptr(list + i * 8) is not int batch || !IsBatch(batch)) { ok = false; break; }
                int qwords = BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(batch + 4));
                batches.Add(RiderModel.ReadChain(pck, batch + 0x10, batch + 0x10 + qwords * 16));
                shaders.Add(BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(table + i * 2)));
            }
            if (ok) models.Add(new PedModel { Offset = o, Batches = batches, BatchShaders = shaders });
        }
        return models;
    }

    private static uint U32(byte[] s, int at) => BinaryPrimitives.ReadUInt32LittleEndian(s.AsSpan(at));
}

using System.Buffers.Binary;

namespace MC3DE.Formats.Models;

/// <summary>A pedestrian body (e.g. <c>SANmped01</c>) and its three detail levels, highest first.</summary>
public sealed record PedBody(string Name, IReadOnlyList<PedModel> Lods);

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

    /// <summary>
    /// The pack's bodies with their three detail levels, highest first. The body table is { → list, u16 n, u16 n };
    /// each list entry → { 1, → …, → name (e.g. "SANmped01"), → previous entry }, and the 0x7A0318 object at entry
    /// + 0x28 has +0x0C → a list whose +0x10.. holds three LOD entries { 0x10000, type, → LOD record }; an LOD record
    /// starts with → the mesh container (then 1, 1, → …, f32 radius).
    /// </summary>
    public static IReadOnlyList<PedBody> ReadBodies(byte[] pck)
    {
        var models = ReadAll(pck).ToDictionary(m => m.Offset);
        long bias = (long)U32(pck, 0) - 0x80;
        int Ptr(int at)
        {
            long t = U32(pck, at) - bias;
            return t >= 0x80 && t + 0x40 <= pck.Length ? (int)t : -1;
        }
        string? Name(int at)
        {
            if (at < 0) return null;
            int end = Array.IndexOf(pck, (byte)0, at, Math.Min(32, pck.Length - at));
            if (end <= at) return null;
            string n = System.Text.Encoding.ASCII.GetString(pck, at, end - at);
            return n.Length >= 6 && n[^5..^2] == "ped" && n.All(char.IsAsciiLetterOrDigit) ? n : null;
        }
        for (int t = 0x80; t + 8 <= pck.Length; t += 4)
        {
            int n = BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(t + 4));
            if (n is 0 or > 8 || BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(t + 6)) != n) continue;
            int list = Ptr(t);
            if (list < 0) continue;
            var bodies = new List<PedBody>();
            for (int i = 0; i < n; i++)
            {
                int entry = Ptr(list + i * 4);
                string? name = entry < 0 ? null : Name(Ptr(entry + 8));
                if (name is null || U32(pck, entry + 0x28) >> 16 != 0x7A) break;
                int lodList = Ptr(entry + 0x28 + 0x0C);
                var lods = new List<PedModel>();
                for (int l = 0; l < 3 && lodList >= 0; l++)
                {
                    int lodEntry = Ptr(lodList + 0x10 + l * 4);
                    int record = lodEntry < 0 ? -1 : Ptr(lodEntry + 8);
                    if (record >= 0 && models.TryGetValue(Ptr(record), out var m)) lods.Add(m);
                }
                if (lods.Count != 3) break;
                bodies.Add(new PedBody(name, lods));
            }
            if (bodies.Count == n) return bodies;
        }
        return [];
    }

    /// <summary>
    /// The bodies' textures by name (e.g. <c>SANmped01a1.tex</c>, four <c>a</c> and four <c>b</c> per body), as level-0
    /// <see cref="Textures.CityTexture"/>s: city texture objects whose type word is 0x793638 (0x7A1C20 in Tokyo) and
    /// whose +0x78 points at the name.
    /// </summary>
    public static IReadOnlyDictionary<string, Textures.CityTexture> ReadTextures(byte[] pck)
    {
        long bias = (long)U32(pck, 0) - 0x80;
        var names = new Dictionary<int, string>();
        for (int at = pck.AsSpan().IndexOf(".tex\0"u8); at > 0; )
        {
            int start = at;
            while (start > 0 && pck[start - 1] is >= 0x20 and < 0x7F) start--;
            names[start] = System.Text.Encoding.ASCII.GetString(pck, start, at + 4 - start);
            int next = pck.AsSpan(at + 5).IndexOf(".tex\0"u8);
            at = next < 0 ? -1 : at + 5 + next;
        }
        var tagged = new Dictionary<int, string>();
        for (int o = 0x80; o + 0x80 <= pck.Length; o += 16)
            if (names.TryGetValue((int)(U32(pck, o + 0x78) - bias), out var name)) tagged[o] = name;
        if (tagged.Count == 0) return new Dictionary<string, Textures.CityTexture>();
        uint tag = tagged.Keys.Select(o => U32(pck, o)).Where(t => t is > 0x700000 and < 0x800000).GroupBy(t => t).MaxBy(g => g.Count())?.Key ?? 0;
        if (tag == 0) return new Dictionary<string, Textures.CityTexture>();
        var result = new Dictionary<string, Textures.CityTexture>();
        foreach (var t in Textures.CityTextures.Find(pck, tag - Textures.CityTextures.Tag))
            if (t.Level == 0 && tagged.TryGetValue(t.ObjectOffset, out var name)) result[name] = t;
        return result;
    }

    private static uint U32(byte[] s, int at) => BinaryPrimitives.ReadUInt32LittleEndian(s.AsSpan(at));
}

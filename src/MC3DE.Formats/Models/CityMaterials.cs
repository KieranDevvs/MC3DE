using System.Buffers.Binary;
using MC3DE.Formats.Textures;

namespace MC3DE.Formats.Models;

/// <summary>
/// City material resolution (see docs/formats/city.md):
/// <code>
/// city header +0x08 u32 tableCount (18), +0x0C ptr tables
/// table (tag 0x007A1FB8): { tag, ptr entries, u16 count (one per material ID), u16 capacity }
/// entries[materialId] -> shader object for that table's pass, or null
/// mesh header +0x0C -> u16 material IDs (one per mesh material)
/// </code>
/// A material's base texture is the first texture object reachable from its pass objects, in table order:
/// a field pointing at a texture object (tag 0x007A2320), or at a binding (tag 0x007A20E0) whose +0x0C does.
/// </summary>
public sealed class CityMaterials
{
    public const uint TableTag = 0x007A1FB8;
    public const uint BindingTag = 0x007A20E0;

    private readonly byte[] _data;
    private readonly uint _base;
    private readonly List<(int Entries, int Count)> _tables = [];

    public CityMaterials(byte[] data)
    {
        _data = data;
        _base = U32(0) - 0x80;
        int count = (int)U32(0x88);
        if (count is < 1 or > 64 || !Valid(U32(0x8C))) return;
        int first = Reb(U32(0x8C));
        for (int t = 0; t < count; t++)
        {
            int h = first + 16 * t;
            if (h + 12 > data.Length || U32(h) != TableTag || !Valid(U32(h + 4))) break;
            _tables.Add((Reb(U32(h + 4)), BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(h + 8))));
        }
    }

    public int TableCount => _tables.Count;

    /// <summary>The material IDs of a city mesh (u16 array at the mesh header's +0x0C).</summary>
    public IReadOnlyList<int> MaterialIds(int meshHeader)
    {
        int count = BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(meshHeader + 8));
        if (!Valid(U32(meshHeader + 0x0C))) return [];
        int table = Reb(U32(meshHeader + 0x0C));
        var ids = new int[count];
        for (int k = 0; k < count; k++) ids[k] = BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(table + 2 * k));
        return ids;
    }

    /// <summary>File offset of the material's base texture object, or -1.</summary>
    public int TextureObject(int materialId)
    {
        foreach (var (entries, count) in _tables)
        {
            if (materialId >= count) continue;
            uint p = U32(entries + 4 * materialId);
            if (!Valid(p)) continue;
            int obj = Reb(p);
            for (int f = 4; f <= 0x40 && obj + f + 4 <= _data.Length; f += 4)
            {
                uint q = U32(obj + f);
                if (!Valid(q)) continue;
                int target = Reb(q);
                if (U32(target) == CityTextures.Tag) return target;
                if (U32(target) == BindingTag && Valid(U32(target + 12)) && U32(Reb(U32(target + 12))) == CityTextures.Tag)
                    return Reb(U32(target + 12));
            }
        }
        return -1;
    }

    private uint U32(int o) => o >= 0 && o + 4 <= _data.Length ? BinaryPrimitives.ReadUInt32LittleEndian(_data.AsSpan(o)) : 0;
    private bool Valid(uint p) => p >= _base + 0x80 && p - _base < (uint)_data.Length - 4;
    private int Reb(uint p) => (int)(p - _base);
}

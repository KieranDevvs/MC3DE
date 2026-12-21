using System.Buffers.Binary;
using MC3DE.Formats.Ps2;

namespace MC3DE.Formats.Archives;

/// <summary>A texture found inside a pf05 slot.</summary>
/// <param name="Slot">Slot index.</param>
/// <param name="ObjectOffset">Offset of the texture object (vtable 0x007A27A8) in the slot.</param>
/// <param name="DataOffset">Offset of level 0's indices in <paramref name="DataSlot"/>.</param>
/// <param name="Name">The object's name (+0x78), or that of the matching named-texture entry, if any.</param>
/// <param name="ClutOffset">Offset of the CLUT in <paramref name="DataSlot"/>.</param>
/// <param name="DataSlot">The slot holding the texels (a variant rim shares its sibling's).</param>
/// <param name="Upload">The level word +0x08 (<see cref="Textures.CityTexture.Upload"/>).</param>
public sealed record PpfTexture(int Slot, int ObjectOffset, int DataOffset, Tex0 Tex0, int IndexBytes, int TotalBytes, string? Name, int ClutOffset, int DataSlot, uint Upload);

/// <summary>
/// A "pf05" streamed pack (.ppf). See docs/formats/ppf.md.
/// <code>
/// 0x00 "pf05", u32 count, u32 0x11000, u32 entries[count]   entry: low 19 bits = sector offset, bits 20+ = sector count
/// </code>
/// A slot is its textures' image blocks (a 0x90-byte header, indices, CLUT), then serialised objects
/// (texture objects with a GS TEX0 value, named entries, mesh data) and VIF batches.
/// </summary>
public sealed class PpfPack
{
    public const uint TextureVtable = 0x007A27A8;
    public const uint NamedTextureVtable = 0x007A2568;
    private const int SlotHeader = 0x90;

    private readonly byte[] _data;
    public IReadOnlyList<(int Offset, int Length)> Slots { get; }

    public PpfPack(byte[] data)
    {
        if (data.Length < 12 || !data.AsSpan(0, 4).SequenceEqual("pf05"u8))
            throw new InvalidDataException("Not a pf05 pack.");
        _data = data;
        int count = BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(4));
        var slots = new List<(int, int)>(count);
        for (int i = 0; i < count; i++)
        {
            uint e = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(12 + i * 4));
            int off = (int)(e & 0x7FFFF) * 2048, len = (int)(e >> 20) * 2048;
            slots.Add(off + len <= data.Length ? (off, len) : (off, Math.Max(0, data.Length - off)));
        }
        Slots = slots;
    }

    public ReadOnlySpan<byte> Slot(int index) => _data.AsSpan(Slots[index].Offset, Slots[index].Length);

    /// <summary>
    /// The image blocks of a slot without an object area (`shared_tex.ppf` slots 0-16): each is a 0x90-byte header
    /// (+0x0C u32 the block's length, header included, a multiple of 256 except at a slot's end; +0x10 0xCDCDCDCD
    /// fill) followed by the texels (indices, then the CLUT). Returns (block offset, block length) until a header
    /// without the fill or with length 0. The images' descriptors are the decal pack's registered texture objects.
    /// </summary>
    public IReadOnlyList<(int Offset, int Length)> Blocks(int slot)
    {
        var s = Slot(slot);
        var result = new List<(int, int)>();
        int p = 0;
        while (p + SlotHeader <= s.Length && BinaryPrimitives.ReadUInt32LittleEndian(s[(p + 0x10)..]) == 0xCDCDCDCD)
        {
            int len = (int)BinaryPrimitives.ReadUInt32LittleEndian(s[(p + 0x0C)..]);
            if (len <= 0) break;
            result.Add((p, len));
            p += len;
        }
        return result;
    }

    /// <summary>
    /// Texture objects in a slot, in order. The class is the city's texture object (<see cref="Textures.CityTextures"/>):
    /// level 0's image block at +0x4C in the slot the handle +0x50 names (pack &lt;&lt; 23 | slot; pack 0 = this slot),
    /// its texels 0x90 bytes in; +0x80 u16 the last level's index bytes / 16, after which the CLUT lies, and +0x86 the
    /// level count. +0x08 is the upload word, the same for every image of one size and format.
    /// </summary>
    public IReadOnlyList<PpfTexture> Textures(int slot)
    {
        var s = Slot(slot);
        var names = NamedEntries(s);
        uint? slotBase = SlotBase(slot);
        var result = new List<PpfTexture>();
        for (int o = SlotHeader; o + 0x90 <= s.Length; o += 16)
        {
            if (BinaryPrimitives.ReadUInt32LittleEndian(s[o..]) != TextureVtable) continue;
            uint upload = BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 8)..]);
            int indexBytes = BinaryPrimitives.ReadUInt16LittleEndian(s[(o + 12)..]) * 256;
            int totalBytes = BinaryPrimitives.ReadUInt16LittleEndian(s[(o + 14)..]) * 256;
            var tex0 = new Tex0(BinaryPrimitives.ReadUInt64LittleEndian(s[(o + 16)..]));
            if (totalBytes <= 0 || tex0.Width > 1024 || tex0.Height > 1024) continue;
            uint handle = BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 0x50)..]);
            int dataSlot = handle >> 23 != 0 ? (int)(handle & 0x7FFFFF) : slot;
            int last = Math.Clamp((int)s[o + 0x86], 1, 4) - 1;
            long data = BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 0x4C)..]) + (long)SlotHeader;
            long clut = BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 0x4C + 12 * last)..]) + (long)SlotHeader
                + 16 * BinaryPrimitives.ReadUInt16LittleEndian(s[(o + 0x80)..]);
            // Filler in the object area can hold the tag too: a real object's image block has its header's fill.
            if (dataSlot >= Slots.Count || Slots[dataSlot].Length < Math.Max(totalBytes, Math.Max(data, clut + 64))
                || BinaryPrimitives.ReadUInt32LittleEndian(Slot(dataSlot)[((int)data - 0x80)..]) != 0xCDCDCDCD) continue;
            string? name = names.GetValueOrDefault(o);
            if (slotBase is { } b && BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 0x78)..]) - b is var at && at < s.Length
                && s[(int)at..].IndexOf((byte)0) is > 0 and < 64 and var end)
                name = System.Text.Encoding.ASCII.GetString(s.Slice((int)at, end));
            result.Add(new PpfTexture(slot, o, (int)data, tex0, indexBytes, totalBytes, name, (int)clut, dataSlot, upload));
        }
        return result;
    }

    /// <summary>Decodes a slot texture's level 0 to RGBA8, as a city texture.</summary>
    public byte[] DecodeRgba(PpfTexture t)
    {
        var s = Slot(t.DataSlot);
        return Formats.Textures.CityTextures.Decode(s[t.DataOffset..], s[t.ClutOffset..], t.Tex0, t.Upload);
    }

    /// <summary>
    /// The address the slot was loaded at when its objects were serialised (pointers inside the slot are
    /// relative to it), derived from a named entry whose name string follows it, else from the model block: a block
    /// header whose first word is the stored address of the model object 0x20 past it (vtable 0x007AA728; the
    /// `shared_tex.ppf` heads 19 and 20, whose textures bind no named entry). Null if the slot has neither.
    /// </summary>
    public uint? SlotBase(int slot)
    {
        var s = Slot(slot);
        for (int o = SlotHeader; o + 16 <= s.Length; o += 16)
            if (BinaryPrimitives.ReadUInt32LittleEndian(s[o..]) == NamedTextureVtable)
                return BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 8)..]) - (uint)(o + 16);
        return ModelBlockBase(slot);
    }

    /// <summary>The model object's vtable (a slot's model block + 0x20).</summary>
    public const uint ModelVtable = 0x007AA728;

    /// <summary>The model block's base, as <see cref="SlotBase"/> takes it, ignoring named entries.</summary>
    public uint? ModelBlockBase(int slot)
    {
        var s = Slot(slot);
        for (int o = 0; o + 0x24 <= s.Length; o += 16)
            if (BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 0x20)..]) == ModelVtable)
                return BinaryPrimitives.ReadUInt32LittleEndian(s[o..]) - (uint)(o + 0x20);
        return null;
    }

    /// <summary>Compiled meshes (e.g. tyres) stored in a slot, as (header offset, mesh).</summary>
    public IReadOnlyList<(int Header, Models.PckMesh Mesh)> Meshes(int slot)
    {
        if (SlotBase(slot) is not { } b) return [];
        var bytes = Slot(slot).ToArray();
        var list = new List<(int, Models.PckMesh)>();
        foreach (int h in Models.PckMesh.FindEmbedded(bytes, b))
        {
            try { list.Add((h, Models.PckMesh.ReadAt(bytes, h, b))); }
            catch (InvalidDataException) { }
        }
        return list;
    }

    /// <summary>Named entries (vtable 0x007A2568): { vtable, flags, ptr name, ptr textureObject }, keyed by texture object offset.</summary>
    private static Dictionary<int, string> NamedEntries(ReadOnlySpan<byte> s)
    {
        var map = new Dictionary<int, string>();
        // Pointers inside a slot use the slot's own load address. Derive it from named entries whose name
        // string immediately follows the entry's header (the usual layout: entry, then its name).
        for (int o = SlotHeader; o + 16 <= s.Length; o += 16)
        {
            if (BinaryPrimitives.ReadUInt32LittleEndian(s[o..]) != NamedTextureVtable) continue;
            uint namePtr = BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 8)..]);
            uint texPtr = BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 12)..]);
            int nameAt = o + 16;
            uint slotBase = namePtr - (uint)nameAt;
            int texAt = (int)(texPtr - slotBase);
            if (texAt < 0 || texAt >= s.Length) continue;
            int end = s[nameAt..].IndexOf((byte)0);
            if (end <= 0) continue;
            map[texAt] = System.Text.Encoding.ASCII.GetString(s.Slice(nameAt, end));
        }
        return map;
    }
}

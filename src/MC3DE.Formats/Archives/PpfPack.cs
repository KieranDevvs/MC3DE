using System.Buffers.Binary;
using MC3DE.Formats.Ps2;

namespace MC3DE.Formats.Archives;

/// <summary>A texture found inside a pf05 slot.</summary>
/// <param name="Slot">Slot index.</param>
/// <param name="ObjectOffset">Offset of the texture object (vtable 0x007A27A8) in the slot.</param>
/// <param name="DataOffset">Offset of the texel data (indices, then CLUT) in the slot.</param>
/// <param name="Name">Name from the matching named-texture entry, if any.</param>
public sealed record PpfTexture(int Slot, int ObjectOffset, int DataOffset, Tex0 Tex0, int IndexBytes, int TotalBytes, string? Name);

/// <summary>
/// A "pf05" streamed pack (.ppf). See docs/formats/ppf.md.
/// <code>
/// 0x00 "pf05", u32 count, u32 0x11000, u32 entries[count]   entry: low 19 bits = sector offset, bits 20+ = sector count
/// </code>
/// A slot is a 0x90-byte header, then texel data for its textures in order, then serialised objects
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
    /// Texture objects in a slot, in order. Texel data is laid out consecutively from the end of the slot
    /// header in the same order (verified on tire.ppf slot 0: a 128x128 PSMT8 tyre texture).
    /// </summary>
    public IReadOnlyList<PpfTexture> Textures(int slot)
    {
        var s = Slot(slot);
        var names = NamedEntries(s);
        var result = new List<PpfTexture>();
        // Several texture objects can share one image (e.g. LOD/state variants of a rim). Field +8 identifies
        // the image; distinct images are stored consecutively from the end of the slot header, in order of
        // first appearance.
        var imageOffsets = new Dictionary<uint, int>();
        int next = SlotHeader;
        for (int o = SlotHeader; o + 0x18 <= s.Length; o += 16)
        {
            if (BinaryPrimitives.ReadUInt32LittleEndian(s[o..]) != TextureVtable) continue;
            uint imageId = BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 8)..]);
            int indexBytes = BinaryPrimitives.ReadUInt16LittleEndian(s[(o + 12)..]) * 256;
            int totalBytes = BinaryPrimitives.ReadUInt16LittleEndian(s[(o + 14)..]) * 256;
            var tex0 = new Tex0(BinaryPrimitives.ReadUInt64LittleEndian(s[(o + 16)..]));
            if (totalBytes <= 0 || tex0.Width > 1024 || tex0.Height > 1024) continue;
            if (!imageOffsets.TryGetValue(imageId, out int data))
            {
                if (next + totalBytes > s.Length) continue;
                imageOffsets[imageId] = data = next;
                next += totalBytes;
            }
            result.Add(new PpfTexture(slot, o, data, tex0, indexBytes, totalBytes, names.GetValueOrDefault(o)));
        }
        return result;
    }

    /// <summary>Decodes a slot texture to RGBA8. Supports PSMT8 (swizzled as PSMCT32) and PSMCT32.</summary>
    public byte[] DecodeRgba(PpfTexture t)
    {
        var s = Slot(t.Slot);
        int w = t.Tex0.Width, h = t.Tex0.Height;
        var rgba = new byte[w * h * 4];
        switch (t.Tex0.Psm)
        {
            case Psm.T8:
            {
                var idx = Gs.UnswizzleT8(s.Slice(t.DataOffset, Math.Min(w * h, t.IndexBytes == 0 ? w * h : t.IndexBytes)), w, h);
                var clut = s.Slice(t.DataOffset + (t.IndexBytes == 0 ? w * h : t.IndexBytes), 1024);
                for (int i = 0; i < w * h; i++)
                {
                    int c = Gs.Csm1(idx[i]) * 4;
                    rgba[i * 4] = clut[c]; rgba[i * 4 + 1] = clut[c + 1]; rgba[i * 4 + 2] = clut[c + 2];
                    rgba[i * 4 + 3] = t.Tex0.HasAlpha ? Gs.Alpha(clut[c + 3]) : (byte)255;
                }
                break;
            }
            case Psm.T4:
            {
                int indexBytes = t.IndexBytes == 0 ? w * h / 2 : t.IndexBytes;
                var idx = Gs.UnswizzleT4(s.Slice(t.DataOffset, indexBytes), w, h);
                var clut = s.Slice(t.DataOffset + indexBytes, 64); // 16 entries, linear
                for (int i = 0; i < w * h; i++)
                {
                    int c = idx[i] * 4;
                    rgba[i * 4] = clut[c]; rgba[i * 4 + 1] = clut[c + 1]; rgba[i * 4 + 2] = clut[c + 2];
                    rgba[i * 4 + 3] = t.Tex0.HasAlpha ? Gs.Alpha(clut[c + 3]) : (byte)255;
                }
                break;
            }
            case Psm.Ct32:
            {
                var px = s.Slice(t.DataOffset, w * h * 4);
                for (int i = 0; i < w * h; i++)
                {
                    rgba[i * 4] = px[i * 4]; rgba[i * 4 + 1] = px[i * 4 + 1]; rgba[i * 4 + 2] = px[i * 4 + 2];
                    rgba[i * 4 + 3] = t.Tex0.HasAlpha ? Gs.Alpha(px[i * 4 + 3]) : (byte)255;
                }
                break;
            }
            default:
                throw new NotSupportedException($"Texture format {t.Tex0.Psm} is not supported yet.");
        }
        return rgba;
    }

    /// <summary>
    /// The address the slot was loaded at when its objects were serialised (pointers inside the slot are
    /// relative to it), derived from a named entry whose name string follows it. Null if the slot has none.
    /// </summary>
    public uint? SlotBase(int slot)
    {
        var s = Slot(slot);
        for (int o = SlotHeader; o + 16 <= s.Length; o += 16)
            if (BinaryPrimitives.ReadUInt32LittleEndian(s[o..]) == NamedTextureVtable)
                return BinaryPrimitives.ReadUInt32LittleEndian(s[(o + 8)..]) - (uint)(o + 16);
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

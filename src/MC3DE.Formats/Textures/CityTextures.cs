using System.Buffers.Binary;
using MC3DE.Formats.Ps2;

namespace MC3DE.Formats.Textures;

/// <summary>A texture object (tag 0x007A2320) from a resident city/streamed file, at one mip level.</summary>
/// <param name="ObjectOffset">File offset of the texture object.</param>
/// <param name="DataOffset">File offset of the level's texel data (indices then CLUT), or -1 if streamed.</param>
/// <param name="StreamRef">Packed stream reference (pack &lt;&lt; 23 | slot) when the level lives in a .ppf slot; 0 if resident.</param>
public sealed record CityTexture(int ObjectOffset, int Level, Tex0 Tex0, int IndexBytes, int TotalBytes, int DataOffset, uint StreamRef, int StreamOffset)
{
    /// <summary>Where the CLUT is: after the last mip level's indices (same encoding as a level location).</summary>
    public (int DataOffset, uint StreamRef, int StreamOffset) Clut { get; init; }

    /// <summary>The level word +0x08 (FUN_002B7ED8's upload): bits 0..4 log2 of the upload width, 5..9 of its height,
    /// 10..15 the upload format (PSMCT32, or the texture's own format for the smallest levels).</summary>
    public uint Upload { get; init; }
    public int UploadWidth => 1 << (int)(Upload & 31);
    public int UploadHeight => 1 << (int)((Upload >> 5) & 31);
    public Psm UploadPsm => PsmOf(Upload);
    internal static Psm PsmOf(uint upload) => (Psm)((upload >> 10) & 0x3F);

    /// <summary>Slot index in the city's .ppf for streamed levels.</summary>
    public int Slot => (int)(StreamRef & 0x7FFFFF);
    public bool IsStreamed => StreamRef >> 23 != 0;
}

/// <summary>
/// City texture objects. Layout (from the game's per-level accessor, FUN_002b7cd0):
/// <code>
/// +0x00 tag 0x007A2320
/// +0x08 + 0x10*k per level k: u32 upload word (log2 w, log2 h, format), u16 index bytes/256, u16 total bytes/256, then u64 TEX0 at +0x10 + 0x10*k
/// +0x48 + 12*k per level k: stream pointer { u32 resolved, u32 offset, u32 ref }  (ref pack bits 0 = resident)
/// +0x86 u8 level count
/// </code>
/// Level data = resolved + 0x90 (skipping a slot-style header). Resident levels point inside the same file.
/// </summary>
public static class CityTextures
{
    public const uint Tag = 0x007A2320;

    public static IReadOnlyList<CityTexture> Find(byte[] data) => Find(data, MC3DE.Formats.Models.CityTags.Delta(data));

    /// <summary>As <see cref="Find(byte[])"/> with an explicit packer tag offset (prop libraries: 0 or Tokyo's 0x488,
    /// from their material table's tag).</summary>
    public static IReadOnlyList<CityTexture> Find(byte[] data, uint tagDelta)
    {
        var result = new List<CityTexture>();
        if (data.Length < 0x100) return result;
        uint baseAddr = BinaryPrimitives.ReadUInt32LittleEndian(data) - 0x80;
        uint tag = Tag + tagDelta;
        for (int o = 0x80; o + 0x90 <= data.Length; o += 16)
        {
            if (BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o)) != tag) continue;
            int allLevels = Math.Clamp((int)data[o + 0x86], 1, 7);
            int levels = allLevels;
            // The CLUT follows the LAST mip level's indices (verified: Atlanta object 0x60420, a brick wall,
            // only decodes with the palette after level 2, which lives in a different slot from level 0).
            var t0 = new Tex0(BinaryPrimitives.ReadUInt64LittleEndian(data.AsSpan(o + 0x10)));
            int last = allLevels - 1;
            int lastW = Math.Max(1, t0.Width >> last), lastH = Math.Max(1, t0.Height >> last);
            int lastIndexBytes = Math.Max(16, lastW * lastH * t0.Bpp / 8);
            uint lastResolved = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o + 0x48 + 12 * last));
            int lastOffset = BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(o + 0x4C + 12 * last));
            uint lastRef = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o + 0x50 + 12 * last));
            int lastResident = lastRef >> 23 == 0 && lastResolved >= baseAddr && lastResolved - baseAddr < (uint)data.Length
                ? (int)(lastResolved - baseAddr) + 0x90 + lastIndexBytes : -1;
            var clut = (lastResident, lastRef, lastOffset + lastIndexBytes);
            for (int k = 0; k < levels; k++)
            {
                uint upload = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o + 0x08 + 0x10 * k));
                ushort idx = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(o + 0x0C + 0x10 * k));
                ushort total = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(o + 0x0E + 0x10 * k));
                var tex0 = new Tex0(BinaryPrimitives.ReadUInt64LittleEndian(data.AsSpan(o + 0x10 + 0x10 * k)));
                if (total == 0 || tex0.Width > 1024 || tex0.Height > 1024) continue;
                uint resolved = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o + 0x48 + 12 * k));
                int streamOffset = BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(o + 0x4C + 12 * k));
                uint reference = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o + 0x50 + 12 * k));
                int dataOffset = -1;
                if (reference >> 23 == 0 && resolved >= baseAddr && resolved - baseAddr + 0x90 + total * 256 <= (uint)data.Length)
                    dataOffset = (int)(resolved - baseAddr) + 0x90;
                result.Add(new CityTexture(o, k, tex0, idx * 256, total * 256, dataOffset, reference, streamOffset) { Clut = clut, Upload = upload });
            }
        }
        return result;
    }

    /// <summary>
    /// Decodes a level to RGBA8. Resident levels read from <paramref name="data"/>; streamed levels from the city's
    /// .ppf (<paramref name="pack"/>) at slot start + stream offset + 0x90.
    /// </summary>
    public static byte[] DecodeRgba(byte[] data, CityTexture t, Archives.PpfPack? pack = null)
    {
        int clutBytes = t.Tex0.Psm == Psm.T4 ? 64 : t.Tex0.Psm == Psm.T8 ? 1024 : 0;
        // Level data: indices only. CLUT: after the last level's indices (possibly another slot).
        var indices = Locate(data, pack, t.DataOffset, t.StreamRef, t.StreamOffset + 0x90, t.IndexBytes);
        var clut = clutBytes == 0 ? [] : Locate(data, pack, t.Clut.DataOffset, t.Clut.StreamRef, t.Clut.StreamOffset + 0x90, clutBytes);
        return Decode(indices, clut, t.Tex0, t.Upload);
    }

    /// <summary>The object's levels 1.. decoded in order, stopping at the first that does not decode (the PS2's own
    /// mips, F-05); empty when it has one level.</summary>
    public static List<byte[]> DecodeLowerLevels(byte[] data, IEnumerable<CityTexture> objectLevels, Archives.PpfPack? pack = null)
    {
        var result = new List<byte[]>();
        foreach (var t in objectLevels.Where(t => t.Level > 0).OrderBy(t => t.Level))
        {
            if (t.Level != result.Count + 1) break;
            try { result.Add(DecodeRgba(data, t, pack)); }
            catch (Exception ex) when (ex is InvalidDataException or InvalidOperationException or NotSupportedException) { break; }
        }
        return result;
    }

    private static ReadOnlySpan<byte> Locate(byte[] data, Archives.PpfPack? pack, int residentOffset, uint reference, int slotOffset, int length)
    {
        if (residentOffset >= 0)
        {
            if (residentOffset + length > data.Length) throw new InvalidDataException("Resident texture data runs past the file.");
            return data.AsSpan(residentOffset, length);
        }
        if (reference >> 23 == 0 || pack is null) throw new InvalidOperationException("Streamed texture level needs its .ppf pack.");
        int slotIndex = (int)(reference & 0x7FFFFF);
        if (slotIndex >= pack.Slots.Count) throw new InvalidDataException("Texture slot out of range.");
        var slot = pack.Slot(slotIndex);
        if (slotOffset < 0 || slotOffset + length > slot.Length) throw new InvalidDataException("Streamed texture runs past its slot.");
        return slot.Slice(slotOffset, length);
    }

    /// <summary>One level from its indices and CLUT; <paramref name="upload"/> is its <see cref="CityTexture.Upload"/>.</summary>
    internal static byte[] Decode(ReadOnlySpan<byte> s, ReadOnlySpan<byte> clutData, Tex0 tex0, uint upload)
    {
        int w = tex0.Width, h = tex0.Height;
        var rgba = new byte[w * h * 4];
        switch (tex0.Psm)
        {
            case Psm.T8:
            {
                // A level uploaded in its own format (the smallest) is in linear order.
                var idx = CityTexture.PsmOf(upload) == Psm.T8 ? s[..(w * h)].ToArray() : Gs.UnswizzleT8(s[..(w * h)], w, h);
                var clut = clutData[..1024];
                for (int i = 0; i < w * h; i++)
                {
                    int c = Gs.Csm1(idx[i]) * 4;
                    rgba[i * 4] = clut[c]; rgba[i * 4 + 1] = clut[c + 1]; rgba[i * 4 + 2] = clut[c + 2];
                    rgba[i * 4 + 3] = tex0.HasAlpha ? Gs.Alpha(clut[c + 3]) : (byte)255;
                }
                break;
            }
            case Psm.T4:
            {
                // Read through GS local memory as FUN_002B7ED8 uploads it: the level at a fresh block, written as its
                // upload image (buffer width ⌈w / 64⌉), sampled as PSMT4 with the TEX0's TBW.
                var idx = upload == 0
                    ? Gs.UnswizzleT4(s[..(w * h / 2)], w, h)
                    : Gs.ReadT4AfterUpload(s[..(w * h / 2)], 1 << (int)(upload & 31), 1 << (int)((upload >> 5) & 31), CityTexture.PsmOf(upload), w, h, Math.Max(1, tex0.Tbw));
                var clut = clutData[..64];
                for (int i = 0; i < w * h; i++)
                {
                    int c = idx[i] * 4;
                    rgba[i * 4] = clut[c]; rgba[i * 4 + 1] = clut[c + 1]; rgba[i * 4 + 2] = clut[c + 2];
                    rgba[i * 4 + 3] = tex0.HasAlpha ? Gs.Alpha(clut[c + 3]) : (byte)255;
                }
                break;
            }
            default:
                throw new NotSupportedException($"City texture format {tex0.Psm} not supported yet.");
        }
        return rgba;
    }
}

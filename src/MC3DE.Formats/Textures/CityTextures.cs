using System.Buffers.Binary;
using MC3DE.Formats.Ps2;

namespace MC3DE.Formats.Textures;

/// <summary>A texture object (tag 0x007A2320) from a resident city/streamed file, at one mip level.</summary>
/// <param name="ObjectOffset">File offset of the texture object.</param>
/// <param name="DataOffset">File offset of the level's texel data (indices then CLUT), or -1 if streamed.</param>
/// <param name="StreamRef">Packed stream reference (pack &lt;&lt; 23 | slot) when the level lives in a .ppf slot; 0 if resident.</param>
public sealed record CityTexture(int ObjectOffset, int Level, Tex0 Tex0, int IndexBytes, int TotalBytes, int DataOffset, uint StreamRef, int StreamOffset)
{
    /// <summary>Slot index in the city's .ppf for streamed levels.</summary>
    public int Slot => (int)(StreamRef & 0x7FFFFF);
    public bool IsStreamed => StreamRef >> 23 != 0;
}

/// <summary>
/// City texture objects. Layout (from the game's per-level accessor, FUN_002b7cd0):
/// <code>
/// +0x00 tag 0x007A2320
/// +0x08 + 8*k  per level k: u32 id, u16 index bytes/256, u16 total bytes/256, then u64 TEX0 at +0x10 + 0x10*k
/// +0x48 + 12*k per level k: stream pointer { u32 resolved, u32 offset, u32 ref }  (ref pack bits 0 = resident)
/// +0x86 u8 level count
/// </code>
/// Level data = resolved + 0x90 (skipping a slot-style header). Resident levels point inside the same file.
/// </summary>
public static class CityTextures
{
    public const uint Tag = 0x007A2320;

    public static IReadOnlyList<CityTexture> Find(byte[] data)
    {
        var result = new List<CityTexture>();
        if (data.Length < 0x100) return result;
        uint baseAddr = BinaryPrimitives.ReadUInt32LittleEndian(data) - 0x80;
        for (int o = 0x80; o + 0x90 <= data.Length; o += 16)
        {
            if (BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o)) != Tag) continue;
            int levels = Math.Clamp((int)data[o + 0x86], 1, 2);
            for (int k = 0; k < levels; k++)
            {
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
                result.Add(new CityTexture(o, k, tex0, idx * 256, total * 256, dataOffset, reference, streamOffset));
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
        // "Total" covers the whole mip chain; this level needs only its indices plus the CLUT that follows them.
        int clutBytes = t.Tex0.Psm == Psm.T4 ? 64 : t.Tex0.Psm == Psm.T8 ? 1024 : 0;
        int needed = t.IndexBytes + clutBytes;
        ReadOnlySpan<byte> s;
        if (t.DataOffset >= 0) s = data.AsSpan(t.DataOffset, Math.Min(needed, data.Length - t.DataOffset));
        else if (t.IsStreamed && pack is not null && t.Slot < pack.Slots.Count)
        {
            var slot = pack.Slot(t.Slot);
            int start = t.StreamOffset + 0x90;
            if (start < 0 || start + needed > slot.Length) throw new InvalidDataException("Streamed texture runs past its slot.");
            s = slot.Slice(start, needed);
        }
        else throw new InvalidOperationException("Streamed texture level needs its .ppf pack.");
        return Decode(s, t);
    }

    private static byte[] Decode(ReadOnlySpan<byte> s, CityTexture t)
    {
        int w = t.Tex0.Width, h = t.Tex0.Height;
        var rgba = new byte[w * h * 4];
        switch (t.Tex0.Psm)
        {
            case Psm.T8:
            {
                var idx = Gs.UnswizzleT8(s[..(w * h)], w, h);
                var clut = s.Slice(t.IndexBytes, 1024);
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
                var idx = Gs.UnswizzleT4(s[..(w * h / 2)], w, h);
                var clut = s.Slice(t.IndexBytes, 64);
                for (int i = 0; i < w * h; i++)
                {
                    int c = idx[i] * 4;
                    rgba[i * 4] = clut[c]; rgba[i * 4 + 1] = clut[c + 1]; rgba[i * 4 + 2] = clut[c + 2];
                    rgba[i * 4 + 3] = t.Tex0.HasAlpha ? Gs.Alpha(clut[c + 3]) : (byte)255;
                }
                break;
            }
            default:
                throw new NotSupportedException($"City texture format {t.Tex0.Psm} not supported yet.");
        }
        return rgba;
    }
}

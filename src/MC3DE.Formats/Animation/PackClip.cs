using System.Buffers.Binary;
using System.Text;

namespace MC3DE.Formats.Animation;

/// <summary>
/// A compiled animation clip embedded in a `.pck` (class tag 0x7AE048; the bike rider clips in `vp_&lt;bike&gt;_g.pck`, F-19).
/// Pointers are stored addresses: file offset = stored − word 0 + 0x80 (as <see cref="Models.PckMesh"/>).
/// <code>
/// clip: +0x00 tag 0x7AE048, +0x04 u16 frames, +0x06 u16 channels, +0x08 u16 flags (bit 12: curve clip, not sampled),
///       +0x18 → sampled data, +0x24 → name
/// sampled data (sampler FUN_004591D0, called through FUN_00457BE0):
///       +0x00 u16 channels, +0x02 u8 tracks, +0x04 → u8 map[channels] (0xFF = constant channel),
///       +0x08 → f32 base[channels], +0x0C → f32 scale[channels], +0x10 → u16 data[frames][tracks]
/// value[c] = base[c] + (map[c] == 0xFF ? 0 : scale[c] · data[frame · tracks + map[c]])
/// </code>
/// The rider's channels are the root translation then three rotations per bone (3 + 3 × bones; anim.md).
/// </summary>
public sealed record PackClip(string Name, int Offset, int Frames, int Channels, int Tracks, byte[] Map, float[] Base,
    float[] Scale, ushort[] Data)
{
    public const uint Tag = 0x7AE048;

    /// <summary>Every sampled clip in a pack, in stored order.</summary>
    public static IReadOnlyList<PackClip> ReadAll(byte[] pck)
    {
        var clips = new List<PackClip>();
        for (int o = 0x80; o + 0x30 <= pck.Length; o += 4)
            if (U32(pck, o) == Tag && Points(pck, o + 0x18) && Points(pck, o + 0x24)) clips.Add(Read(pck, o));
        return clips;
    }

    /// <summary>
    /// The vehicle's clip table (class tag 0x7A1CD8, at pack root +0x4C; the rider reads it as (rider +0xA0)): 17 request
    /// clips (FUN_002E5B90, table +4 + 4·request) then 41 state clips (FUN_002E5BA8, table +0x48 + 4·state). Each entry
    /// is an index into <see cref="ReadAll"/>'s list, or −1 where the slot is empty (states 7..9, 18..20 — streamed — and
    /// 26..35). Empty when the pack has no table.
    /// </summary>
    public static int[] ReadTable(byte[] pck)
    {
        if (pck.Length < 0xD0) return [];
        uint stored = U32(pck, 0);
        uint table = U32(pck, 0x80 + 0x4C);
        if (table == 0 || !Points(pck, 0x80 + 0x4C)) return [];
        int t = checked((int)((long)table - stored + 0x80));
        if (U32(pck, t) != TableTag) return [];
        var clips = ReadAll(pck).Select((c, i) => (c.Offset, i)).ToDictionary(x => x.Offset, x => x.i);
        var entries = new int[TableEntries];
        for (int i = 0; i < entries.Length; i++)
        {
            uint p = U32(pck, t + 4 + 4 * i);
            entries[i] = p == 0 ? -1 : clips[checked((int)((long)p - stored + 0x80))];
        }
        return entries;
    }

    public const uint TableTag = 0x7A1CD8;
    public const int RequestClips = 17, StateClips = 41, TableEntries = RequestClips + StateClips;

    /// <summary>The clip object at file offset <paramref name="offset"/>.</summary>
    public static PackClip Read(byte[] pck, int offset)
    {
        uint stored = U32(pck, 0);
        int At(int o) => checked((int)((long)U32(pck, o) - stored + 0x80));
        int frames = BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(offset + 4));
        int channels = BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(offset + 6));
        int flags = BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(offset + 8));
        if ((flags >> 12 & 1) != 0) throw new NotSupportedException($"curve clip at 0x{offset:X}");
        int name = At(offset + 0x24);
        string text = Encoding.ASCII.GetString(pck, name, Array.IndexOf(pck, (byte)0, name) - name);

        int d = At(offset + 0x18);
        if (BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(d)) != channels)
            throw new InvalidDataException($"clip {text}: channel counts differ");
        int tracks = pck[d + 2];
        int map = At(d + 4), bas = At(d + 8), scale = At(d + 12), data = At(d + 16);
        var m = pck.AsSpan(map, channels).ToArray();
        var b = new float[channels];
        var s = new float[channels];
        for (int c = 0; c < channels; c++)
        {
            b[c] = BinaryPrimitives.ReadSingleLittleEndian(pck.AsSpan(bas + 4 * c));
            s[c] = BinaryPrimitives.ReadSingleLittleEndian(pck.AsSpan(scale + 4 * c));
            if (m[c] != 0xFF && m[c] >= tracks) throw new InvalidDataException($"clip {text}: track {m[c]} ≥ {tracks}");
        }
        var v = new ushort[frames * tracks];
        for (int i = 0; i < v.Length; i++) v[i] = BinaryPrimitives.ReadUInt16LittleEndian(pck.AsSpan(data + 2 * i));
        return new PackClip(text, offset, frames, channels, tracks, m, b, s, v);
    }

    /// <summary>The channel values of one frame (FUN_004591D0).</summary>
    public float[] Sample(int frame)
    {
        var values = new float[Channels];
        for (int c = 0; c < Channels; c++)
            values[c] = Map[c] == 0xFF ? Base[c] : Base[c] + Scale[c] * Data[frame * Tracks + Map[c]];
        return values;
    }

    // A tag match whose data and name pointers lie in the file (the word also occurs as plain data).
    static bool Points(byte[] pck, int o)
    {
        long at = (long)U32(pck, o) - U32(pck, 0) + 0x80;
        return at >= 0x80 && at < pck.Length;
    }

    static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
}

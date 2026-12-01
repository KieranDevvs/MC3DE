using System.Buffers.Binary;
using System.Numerics;

namespace MC3DE.Formats.Animation;

/// <summary>
/// Skeletal / channel animation `.anim` (loader FUN_00457A38 → FUN_004574B8 for `ANI1`; anim.md):
/// <code>
/// "ANI1"  u32 flags   u32 frames   u32 channels   f32 ×3
/// frames × { f32 × (channels + (flags &amp; 0x80 ? 6 : 0))   [vec3 when flags bit 31] }
/// </code>
/// flags: bit 0 loop, bit 7 six extra channels per frame, bit 31 a vec3 per frame. Frame-major.
/// </summary>
public sealed class Anim
{
    public uint Flags;
    public int Channels;
    public Vector3 Header;
    /// <summary>frames × channels values.</summary>
    public required float[][] Frames { get; init; }
    public Vector3[]? FrameVectors;

    public bool Loops => (Flags & 1) != 0;

    public static Anim Read(byte[] d)
    {
        if (d.Length < 28 || !d.AsSpan(0, 4).SequenceEqual("ANI1"u8))
            throw new InvalidDataException("not an ANI1 animation");
        uint flags = BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(4));
        int frames = (int)BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(8));
        int channels = (int)BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(12));
        float F(int o) => BinaryPrimitives.ReadSingleLittleEndian(d.AsSpan(o));
        int per = channels + ((flags & 0x80) != 0 ? 6 : 0);
        bool vec = (flags & 0x8000_0000) != 0;
        int expected = 28 + frames * (per * 4 + (vec ? 12 : 0));
        if (d.Length != expected) throw new InvalidDataException($"size {d.Length}, expected {expected}");
        var data = new float[frames][];
        var vectors = vec ? new Vector3[frames] : null;
        int o = 28;
        for (int f = 0; f < frames; f++)
        {
            data[f] = new float[per];
            for (int c = 0; c < per; c++, o += 4) data[f][c] = F(o);
            if (vectors is not null) { vectors[f] = new(F(o), F(o + 4), F(o + 8)); o += 12; }
        }
        return new Anim { Flags = flags, Channels = channels, Header = new(F(16), F(20), F(24)), Frames = data, FrameVectors = vectors };
    }
}

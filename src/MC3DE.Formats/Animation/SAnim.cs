using System.Buffers.Binary;

namespace MC3DE.Formats.Animation;

/// <summary>
/// Streamed cutscene camera `.sanim` (loader FUN_003138A8, frame decoder FUN_00313AA8; anim.md):
/// <code>
/// "aniD"  u32 frames  u32 values  u32 shift  u32 frameOffset[frames]
/// frame: ceil(values / 4) code bytes (2 bits per value, low bits first), then per value by code:
///        0 unchanged, 1 s8 delta, 2 s16 delta, 3 absolute s32;   value = int / 2^shift
/// </code>
/// Each frame continues from the previous frame's integers (the game also plays it backwards by negating the deltas).
/// </summary>
public static class SAnim
{
    public static float[][] Read(byte[] d)
    {
        if (d.Length < 16 || !d.AsSpan(0, 4).SequenceEqual("aniD"u8)) throw new InvalidDataException("not an aniD stream");
        int frames = BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(4));
        int values = BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(8));
        int shift = BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(12)) & 31;
        float scale = 1f / (1 << shift);
        var acc = new int[values];
        var result = new float[frames][];
        for (int f = 0; f < frames; f++)
        {
            int o = BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(16 + 4 * f));
            int p = o + (values + 3) / 4;
            for (int i = 0; i < values; i++)
            {
                int code = (d[o + i / 4] >> (2 * (i % 4))) & 3;
                switch (code)
                {
                    case 3: acc[i] = BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(p)); p += 4; break;
                    case 2: acc[i] += BinaryPrimitives.ReadInt16LittleEndian(d.AsSpan(p)); p += 2; break;
                    case 1: acc[i] += (sbyte)d[p]; p += 1; break;
                }
            }
            result[f] = acc.Select(v => v * scale).ToArray();
        }
        return result;
    }
}

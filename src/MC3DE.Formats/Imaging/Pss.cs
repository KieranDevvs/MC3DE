using System.Buffers.Binary;

namespace MC3DE.Formats.Imaging;

/// <summary>
/// PSS movie (`VIDEO/*.PSS`, docs/formats/movies.md): an MPEG-2 program stream with video on stream 0xE0 and
/// audio on private stream 1 (0xBD). Every audio payload starts with a 4-byte sub-stream header (FF A0 00 00);
/// the first one then carries `SShd` (u32 size 0x18, type, rate, channels, interleave, 2 × -1) and `SSbd`
/// (u32 size), 0x28 bytes in all, which the player skips (44 bytes on the first packet, 4 on the rest; FUN_003A29C0).
/// A rate of 12000 turns on the 4-bit IMA ADPCM decoder (FUN_003A2350, tables 0x6185C0 / 0x618600): every 0x100
/// bytes are 0x40 left, 0x40 right, 0x40 left, 0x40 right, high nibble first, decoding to 256 samples per channel
/// played at 48 kHz (SPU2 block transfer, FUN_003A15D8). Both channel states start at sample 0 / index 0.
/// </summary>
public static class Pss
{
    public const int AudioRate = 48000;

    public sealed record Movie(byte[] Video, byte[] AudioStream, int AudioType, int AudioHeaderRate, int Channels, int Interleave);

    public static Movie Demux(ReadOnlySpan<byte> d)
    {
        var video = new MemoryStream();
        var audio = new MemoryStream();
        int o = 0;
        bool first = true;
        int type = 0, rate = 0, channels = 0, interleave = 0;
        while (o + 4 <= d.Length)
        {
            uint code = BinaryPrimitives.ReadUInt32BigEndian(d[o..]);
            if (code == 0x1BA) { o += 14 + (d[o + 13] & 7); continue; }
            if (code == 0x1B9) break;
            if ((code >> 8) != 1) throw new InvalidDataException($"bad start code at 0x{o:X}");
            int len = BinaryPrimitives.ReadUInt16BigEndian(d[(o + 4)..]);
            int sid = (int)(code & 0xFF);
            if (sid is 0xE0 or 0xBD)
            {
                int start = o + 9 + d[o + 8], end = o + 6 + len;
                var p = d[start..end];
                if (sid == 0xE0) video.Write(p);
                else
                {
                    int skip = 4;
                    if (first)
                    {
                        if (p.Length < 0x2C || !p.Slice(4, 4).SequenceEqual("SShd"u8)) throw new InvalidDataException("missing SShd");
                        type = BinaryPrimitives.ReadInt32LittleEndian(p[12..]);
                        rate = BinaryPrimitives.ReadInt32LittleEndian(p[16..]);
                        channels = BinaryPrimitives.ReadInt32LittleEndian(p[20..]);
                        interleave = BinaryPrimitives.ReadInt32LittleEndian(p[24..]);
                        skip = 44;
                        first = false;
                    }
                    audio.Write(p[skip..]);
                }
            }
            o += 6 + len;
        }
        return new Movie(video.ToArray(), audio.ToArray(), type, rate, channels, interleave);
    }

    static readonly int[] IndexTable = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];
    static readonly int[] StepTable =
    [
        7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97,
        107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796,
        876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428,
        4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350,
        22385, 24623, 27086, 29794, 32767,
    ];

    /// <summary>FUN_003A2350: decodes `n` nibbles (high first) with state (sample, index).</summary>
    public static void DecodeIma(ReadOnlySpan<byte> src, Span<short> dst, ref int sample, ref int index)
    {
        for (int i = 0; i < dst.Length; i++)
        {
            int b = src[i >> 1];
            int nib = (i & 1) == 0 ? b >> 4 : b & 15;
            int step = StepTable[index];
            index = Math.Clamp(index + IndexTable[nib], 0, 88);
            int diff = step >> 3;
            if ((nib & 4) != 0) diff += step;
            if ((nib & 2) != 0) diff += step >> 1;
            if ((nib & 1) != 0) diff += step >> 2;
            if ((nib & 8) != 0) diff = -diff;
            sample = Math.Clamp(sample + diff, -0x8000, 0x7FFF);
            dst[i] = (short)sample;
        }
    }

    /// <summary>The movie's audio as interleaved stereo 16-bit samples at <see cref="AudioRate"/>. Only the
    /// ADPCM form (header rate 12000) occurs on the disc; whole 0x100-byte blocks are decoded.</summary>
    public static short[] DecodeAudio(Movie m)
    {
        if (m.AudioHeaderRate != 12000) throw new NotSupportedException($"PSS audio rate {m.AudioHeaderRate} (only the 12000 / ADPCM form is traced)");
        int blocks = m.AudioStream.Length / 0x100;
        var outp = new short[blocks * 512];
        Span<short> l = stackalloc short[256], r = stackalloc short[256];
        int ls = 0, li = 0, rs = 0, ri = 0;
        for (int b = 0; b < blocks; b++)
        {
            var src = m.AudioStream.AsSpan(b * 0x100, 0x100);
            DecodeIma(src[0x00..0x40], l[..128], ref ls, ref li);
            DecodeIma(src[0x40..0x80], r[..128], ref rs, ref ri);
            DecodeIma(src[0x80..0xC0], l[128..], ref ls, ref li);
            DecodeIma(src[0xC0..0x100], r[128..], ref rs, ref ri);
            for (int i = 0; i < 256; i++) { outp[b * 512 + 2 * i] = l[i]; outp[b * 512 + 2 * i + 1] = r[i]; }
        }
        return outp;
    }
}

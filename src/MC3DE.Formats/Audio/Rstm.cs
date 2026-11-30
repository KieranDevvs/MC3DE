using System.Buffers.Binary;

namespace MC3DE.Formats.Audio;

/// <summary>
/// An "RSTM" stream from STREAMS.DAT (music/speech).
/// <code>
/// 0x00 "RSTM"
/// 0x04 u32 0
/// 0x08 u32 sample rate (e.g. 18000)
/// 0x0C u32 channels
/// 0x18 u32 data size
/// 0x1C u32 channels x 16 (interleave: one 16-byte ADPCM frame per channel, alternating)
/// 0x800 PS-ADPCM data
/// </code>
/// Stereo interleave verified by left/right correlation (~0.99 at 16 bytes, ~0 at any other block size).
/// </summary>
public sealed record Rstm(int SampleRate, int Channels, int DataOffset, int DataSize)
{
    public const int HeaderSize = 0x800;

    public static Rstm? TryRead(ReadOnlySpan<byte> data)
    {
        if (data.Length < HeaderSize || !data[..4].SequenceEqual("RSTM"u8)) return null;
        int rate = BinaryPrimitives.ReadInt32LittleEndian(data[8..]);
        int channels = BinaryPrimitives.ReadInt32LittleEndian(data[12..]);
        int size = BinaryPrimitives.ReadInt32LittleEndian(data[0x18..]);
        if (rate is < 4000 or > 96000 || channels is < 1 or > 8) return null;
        return new Rstm(rate, channels, HeaderSize, Math.Min(size, data.Length - HeaderSize));
    }

    /// <summary>Decodes to interleaved 16-bit PCM (one sample per channel per frame, WAV order).</summary>
    public short[] Decode(ReadOnlySpan<byte> data)
    {
        var body = data.Slice(DataOffset, DataSize);
        if (Channels == 1) return PsAdpcm.Decode(body);

        // De-interleave 16-byte frames per channel, decode each, then interleave samples.
        int frames = body.Length / 16 / Channels;
        var perChannel = new short[Channels][];
        for (int c = 0; c < Channels; c++)
        {
            var mono = new byte[frames * 16];
            for (int f = 0; f < frames; f++)
                body.Slice((f * Channels + c) * 16, 16).CopyTo(mono.AsSpan(f * 16));
            perChannel[c] = PsAdpcm.Decode(mono);
        }
        int n = perChannel.Min(p => p.Length);
        var pcm = new short[n * Channels];
        for (int i = 0; i < n; i++)
            for (int c = 0; c < Channels; c++)
                pcm[i * Channels + c] = perChannel[c][i];
        return pcm;
    }
}

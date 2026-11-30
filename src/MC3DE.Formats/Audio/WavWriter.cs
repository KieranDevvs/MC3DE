using System.Buffers.Binary;

namespace MC3DE.Formats.Audio;

/// <summary>Writes 16-bit PCM WAV files.</summary>
public static class WavWriter
{
    public static void Write(Stream output, short[] samples, int sampleRate, int channels = 1)
    {
        int dataBytes = samples.Length * 2;
        Span<byte> h = stackalloc byte[44];
        "RIFF"u8.CopyTo(h);
        BinaryPrimitives.WriteInt32LittleEndian(h[4..], 36 + dataBytes);
        "WAVEfmt "u8.CopyTo(h[8..]);
        BinaryPrimitives.WriteInt32LittleEndian(h[16..], 16);
        BinaryPrimitives.WriteInt16LittleEndian(h[20..], 1);                       // PCM
        BinaryPrimitives.WriteInt16LittleEndian(h[22..], (short)channels);
        BinaryPrimitives.WriteInt32LittleEndian(h[24..], sampleRate);
        BinaryPrimitives.WriteInt32LittleEndian(h[28..], sampleRate * channels * 2);
        BinaryPrimitives.WriteInt16LittleEndian(h[32..], (short)(channels * 2));
        BinaryPrimitives.WriteInt16LittleEndian(h[34..], 16);
        "data"u8.CopyTo(h[36..]);
        BinaryPrimitives.WriteInt32LittleEndian(h[40..], dataBytes);
        output.Write(h);
        var buf = new byte[dataBytes];
        Buffer.BlockCopy(samples, 0, buf, 0, dataBytes);
        output.Write(buf);
    }

    public static void Write(string path, short[] samples, int sampleRate, int channels = 1)
    {
        using var f = File.Create(path);
        Write(f, samples, sampleRate, channels);
    }
}

namespace MC3DE.Formats.Audio;

/// <summary>
/// Sony PS-ADPCM ("VAG") decoder: 16-byte frames of { shift/filter byte, flags byte, 14 bytes = 28 4-bit samples }.
/// </summary>
public static class PsAdpcm
{
    private static readonly double[,] Coefficients =
    {
        { 0.0, 0.0 }, { 60.0 / 64, 0.0 }, { 115.0 / 64, -52.0 / 64 }, { 98.0 / 64, -55.0 / 64 }, { 122.0 / 64, -60.0 / 64 },
    };

    /// <summary>Decodes mono PS-ADPCM to 16-bit PCM. Stops at an end flag (flags bit 0) when <paramref name="stopAtEnd"/>.</summary>
    public static short[] Decode(ReadOnlySpan<byte> data, bool stopAtEnd = false)
    {
        int frames = data.Length / 16;
        var output = new List<short>(frames * 28);
        double s1 = 0, s2 = 0;
        for (int f = 0; f < frames; f++)
        {
            var frame = data.Slice(f * 16, 16);
            int shift = frame[0] & 0x0F;
            int filter = Math.Min(frame[0] >> 4, 4);
            byte flags = frame[1];
            for (int i = 0; i < 28; i++)
            {
                int nibble = (frame[2 + i / 2] >> ((i & 1) * 4)) & 0x0F;
                int sample = (short)(nibble << 12) >> shift;              // sign-extend, then scale
                double value = sample + s1 * Coefficients[filter, 0] + s2 * Coefficients[filter, 1];
                s2 = s1;
                s1 = value;
                output.Add((short)Math.Clamp(Math.Round(value), short.MinValue, short.MaxValue));
            }
            if (stopAtEnd && (flags & 1) != 0) break;
        }
        return [.. output];
    }
}

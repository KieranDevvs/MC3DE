using System.Buffers.Binary;

namespace MC3DE.Formats.Imaging;

/// <summary>
/// The engine's movie frame file (`.mjv`, our own format; docs/formats/movies.md): every frame of a PSS movie as
/// a baseline JPEG, so the engine needs no MPEG-2 decoder.
/// <code>
/// "MJV1"  u32 width  u32 height  u32 fps numerator  u32 fps denominator  u32 frames
/// u64 offsets[frames + 1] (from the start of the file)  JPEG data
/// </code>
/// </summary>
public static class MovieFrames
{
    /// <summary>Splits a concatenated JPEG stream (ffmpeg image2pipe) at its SOI / EOI markers.</summary>
    public static List<(int Start, int Length)> SplitJpegs(ReadOnlySpan<byte> s)
    {
        var list = new List<(int, int)>();
        int i = 0;
        while (i + 4 <= s.Length)
        {
            if (s[i] != 0xFF || s[i + 1] != 0xD8) throw new InvalidDataException($"no JPEG at {i}");
            int start = i;
            i += 2;
            // Walk the marker segments to the scan, then the entropy-coded data to EOI.
            while (true)
            {
                if (s[i] != 0xFF) throw new InvalidDataException($"bad marker at {i}");
                byte mk = s[i + 1];
                if (mk == 0xFF) { i++; continue; }
                int len = (s[i + 2] << 8) | s[i + 3];
                i += 2 + len;
                if (mk == 0xDA) break;
            }
            while (!(s[i] == 0xFF && s[i + 1] == 0xD9)) i++;
            i += 2;
            list.Add((start, i - start));
        }
        return list;
    }

    /// Check the engine index and PCM lengths without decoding either payload.
    public static bool CompletePair(Stream video, Stream audio)
    {
        using var reader = new BinaryReader(video, System.Text.Encoding.UTF8, leaveOpen: true);
        if (video.Length < 40 || audio.Length < 44 || !reader.ReadBytes(4).AsSpan().SequenceEqual("MJV1"u8)) return false;
        for (int i = 0; i < 4; i++) if (reader.ReadInt32() <= 0) return false;
        int count = reader.ReadInt32();
        long expected = 32L + 8L * count;
        if (count <= 0 || expected >= video.Length || reader.ReadInt64() != expected) return false;
        for (int i = 0; i < count; i++)
        {
            long end = reader.ReadInt64();
            if (end <= expected || end > video.Length) return false;
            expected = end;
        }
        Span<byte> header = stackalloc byte[44];
        audio.ReadExactly(header);
        return expected == video.Length && header[..4].SequenceEqual("RIFF"u8)
            && header[8..16].SequenceEqual("WAVEfmt "u8) && header[36..40].SequenceEqual("data"u8)
            && BinaryPrimitives.ReadUInt32LittleEndian(header[4..]) == audio.Length - 8
            && BinaryPrimitives.ReadUInt32LittleEndian(header[40..]) == audio.Length - 44;
    }

    public static void Write(Stream o, int width, int height, int fpsNum, int fpsDen, byte[] jpegStream)
    {
        var frames = SplitJpegs(jpegStream);
        var head = new byte[24 + 8 * (frames.Count + 1)];
        "MJV1"u8.CopyTo(head);
        BinaryPrimitives.WriteInt32LittleEndian(head.AsSpan(4), width);
        BinaryPrimitives.WriteInt32LittleEndian(head.AsSpan(8), height);
        BinaryPrimitives.WriteInt32LittleEndian(head.AsSpan(12), fpsNum);
        BinaryPrimitives.WriteInt32LittleEndian(head.AsSpan(16), fpsDen);
        BinaryPrimitives.WriteInt32LittleEndian(head.AsSpan(20), frames.Count);
        long off = head.Length;
        for (int k = 0; k < frames.Count; k++)
        {
            BinaryPrimitives.WriteInt64LittleEndian(head.AsSpan(24 + 8 * k), off);
            off += frames[k].Length;
        }
        BinaryPrimitives.WriteInt64LittleEndian(head.AsSpan(24 + 8 * frames.Count), off);
        o.Write(head);
        foreach (var (st, len) in frames) o.Write(jpegStream, st, len);
    }
}

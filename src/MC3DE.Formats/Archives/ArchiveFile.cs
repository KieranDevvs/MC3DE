using System.IO.Compression;
using Microsoft.Win32.SafeHandles;

namespace MC3DE.Formats.Archives;

/// <summary>
/// Shared plumbing: reads from a file (thread-safe positional reads) or an in-memory buffer
/// (archives nested inside other archives, e.g. vp_*.dat inside ASSETS.DAT).
/// </summary>
public abstract class ArchiveFile : IGameArchive
{
    private readonly SafeFileHandle? _handle;
    private readonly byte[]? _memory;

    protected ArchiveFile(string path) =>
        _handle = File.OpenHandle(path, FileMode.Open, FileAccess.Read, FileShare.Read, FileOptions.RandomAccess);

    protected ArchiveFile(byte[] data) => _memory = data;

    public abstract IReadOnlyList<ArchiveEntry> Entries { get; }

    public byte[] Read(ArchiveEntry entry)
    {
        int stored = entry.StoredSize == 0 ? entry.Size : entry.StoredSize;
        var raw = ReadAt(entry.Offset, stored);
        if (!entry.IsCompressed)
            return raw;

        var output = new byte[entry.Size];
        using var inflater = new DeflateStream(new MemoryStream(raw), CompressionMode.Decompress);
        inflater.ReadExactly(output);
        return output;
    }

    protected byte[] ReadAt(long offset, int length)
    {
        var buf = new byte[length];
        int read;
        if (_memory is not null)
        {
            if (offset < 0 || offset + length > _memory.Length) throw new InvalidDataException("Archive ended unexpectedly.");
            Buffer.BlockCopy(_memory, (int)offset, buf, 0, length);
            read = length;
        }
        else read = RandomAccess.Read(_handle!, buf, offset);
        if (read != length)
            throw new InvalidDataException("Archive ended unexpectedly.");
        return buf;
    }

    public void Dispose()
    {
        _handle?.Dispose();
        GC.SuppressFinalize(this);
    }
}

using System.IO.Compression;
using Microsoft.Win32.SafeHandles;

namespace MC3DE.Formats.Archives;

/// <summary>Shared plumbing: a thread-safe file handle and entry reading.</summary>
public abstract class ArchiveFile : IGameArchive
{
    protected readonly SafeFileHandle Handle;

    protected ArchiveFile(string path) =>
        Handle = File.OpenHandle(path, FileMode.Open, FileAccess.Read, FileShare.Read, FileOptions.RandomAccess);

    public abstract IReadOnlyList<ArchiveEntry> Entries { get; }

    public byte[] Read(ArchiveEntry entry)
    {
        int stored = entry.StoredSize == 0 ? entry.Size : entry.StoredSize;
        var raw = new byte[stored];
        RandomAccess.Read(Handle, raw, entry.Offset);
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
        if (RandomAccess.Read(Handle, buf, offset) != length)
            throw new InvalidDataException("Archive ended unexpectedly.");
        return buf;
    }

    public void Dispose()
    {
        Handle.Dispose();
        GC.SuppressFinalize(this);
    }
}

using System.Buffers.Binary;

namespace MC3DE.Formats.Archives;

/// <summary>
/// "Hash" archive (STREAMS.DAT): names are stored only as 32-bit hashes.
/// <code>
/// 0x0  char[4] "Hash"
/// 0x4  u32     count
/// 0x8  count x { u32 nameHash, u32 offset, u32 size }
/// </code>
/// </summary>
public sealed class HashArchive : ArchiveFile
{
    private readonly List<ArchiveEntry> _entries = [];

    private HashArchive(string path) : base(path) { }

    public override IReadOnlyList<ArchiveEntry> Entries => _entries;

    /// <summary>Name hash for each entry, same order as <see cref="Entries"/>.</summary>
    public IReadOnlyList<uint> NameHashes { get; private set; } = [];

    public static HashArchive Open(string path)
    {
        var a = new HashArchive(path);
        try { a.Load(); return a; }
        catch { a.Dispose(); throw; }
    }

    private void Load()
    {
        var header = ReadAt(0, 8);
        if (!header.AsSpan(0, 4).SequenceEqual("Hash"u8))
            throw new InvalidDataException("Not a Hash archive.");
        int count = BinaryPrimitives.ReadInt32LittleEndian(header.AsSpan(4));

        var dir = ReadAt(8, count * 12);
        var hashes = new uint[count];
        for (int i = 0; i < count; i++)
        {
            var e = dir.AsSpan(i * 12, 12);
            hashes[i] = BinaryPrimitives.ReadUInt32LittleEndian(e);
            uint offset = BinaryPrimitives.ReadUInt32LittleEndian(e[4..]);
            int size = BinaryPrimitives.ReadInt32LittleEndian(e[8..]);
            _entries.Add(new ArchiveEntry(i, $"#{hashes[i]:x8}", offset, size, size));
        }
        NameHashes = hashes;
    }
}

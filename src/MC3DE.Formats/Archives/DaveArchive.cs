using System.Buffers.Binary;
using System.Text;

namespace MC3DE.Formats.Archives;

/// <summary>
/// "Dave"/"DAVE" archive (ASSETS.DAT, TEXTURE.DAT, BANKS.DAT).
/// <code>
/// 0x000  char[4] magic      "DAVE" = plain names, "Dave" = 6-bit packed names
/// 0x004  u32     count
/// 0x008  u32     dirSize
/// 0x00C  u32     namesSize
/// 0x800          count x { u32 nameOffset, u32 dataOffset, u32 size, u32 storedSize }
/// 0x800+dirSize  name table
/// </code>
/// </summary>
public sealed class DaveArchive : ArchiveFile
{
    private const int DirectoryStart = 0x800;
    private readonly List<ArchiveEntry> _entries = [];

    private DaveArchive(string path) : base(path) { }
    private DaveArchive(byte[] data) : base(data) { }

    /// <summary>Opens an archive held in memory (e.g. a vp_*.dat read out of ASSETS.DAT).</summary>
    public static DaveArchive Open(byte[] data)
    {
        var a = new DaveArchive(data);
        try { a.Load(); return a; }
        catch { a.Dispose(); throw; }
    }

    public override IReadOnlyList<ArchiveEntry> Entries => _entries;

    /// <summary>True for "Dave" archives whose names are 6-bit packed.</summary>
    public bool PackedNames { get; private set; }

    public static DaveArchive Open(string path)
    {
        var a = new DaveArchive(path);
        try { a.Load(); return a; }
        catch { a.Dispose(); throw; }
    }

    private void Load()
    {
        var header = ReadAt(0, 16);
        var magic = header.AsSpan(0, 4);
        if (magic.SequenceEqual("Dave"u8)) PackedNames = true;
        else if (!magic.SequenceEqual("DAVE"u8)) throw new InvalidDataException("Not a Dave archive.");

        int count = BinaryPrimitives.ReadInt32LittleEndian(header.AsSpan(4));
        int dirSize = BinaryPrimitives.ReadInt32LittleEndian(header.AsSpan(8));
        int namesSize = BinaryPrimitives.ReadInt32LittleEndian(header.AsSpan(12));

        var dir = ReadAt(DirectoryStart, count * 16);
        var names = ReadAt(DirectoryStart + dirSize, namesSize);

        string? previous = null;
        for (int i = 0; i < count; i++)
        {
            var e = dir.AsSpan(i * 16, 16);
            int nameOffset = BinaryPrimitives.ReadInt32LittleEndian(e);
            uint dataOffset = BinaryPrimitives.ReadUInt32LittleEndian(e[4..]);
            int size = BinaryPrimitives.ReadInt32LittleEndian(e[8..]);
            int stored = BinaryPrimitives.ReadInt32LittleEndian(e[12..]);

            string name = PackedNames
                ? DaveNameDecoder.Decode(names, nameOffset, previous)
                : ReadCString(names, nameOffset);
            previous = name;
            _entries.Add(new ArchiveEntry(i, name, dataOffset, size, stored));
        }
    }

    private static string ReadCString(byte[] table, int offset)
    {
        int end = Array.IndexOf(table, (byte)0, offset);
        return Encoding.ASCII.GetString(table, offset, (end < 0 ? table.Length : end) - offset);
    }
}

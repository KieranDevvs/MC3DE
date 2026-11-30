namespace MC3DE.Formats.Archives;

/// <summary>Read-only access to one of the game's .DAT archives.</summary>
public interface IGameArchive : IDisposable
{
    IReadOnlyList<ArchiveEntry> Entries { get; }

    /// <summary>Reads an entry's contents, decompressing if needed.</summary>
    byte[] Read(ArchiveEntry entry);
}

/// <summary>Opens any supported archive by sniffing its magic.</summary>
public static class GameArchive
{
    public static IGameArchive Open(string path)
    {
        Span<byte> magic = stackalloc byte[4];
        using (var f = File.OpenRead(path))
            f.ReadExactly(magic);

        return magic switch
        {
            [(byte)'D', (byte)'a', (byte)'v', (byte)'e'] or
            [(byte)'D', (byte)'A', (byte)'V', (byte)'E'] => DaveArchive.Open(path),
            [(byte)'H', (byte)'a', (byte)'s', (byte)'h'] => HashArchive.Open(path),
            _ => throw new InvalidDataException($"{Path.GetFileName(path)}: unknown archive magic."),
        };
    }
}

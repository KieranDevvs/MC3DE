namespace MC3DE.Formats.Archives;

/// <summary>One file inside a game archive.</summary>
/// <param name="Index">Position in the archive's directory.</param>
/// <param name="Name">Path inside the archive (forward slashes), or a hash placeholder when names are not stored.</param>
/// <param name="Offset">Absolute byte offset of the stored data in the archive file.</param>
/// <param name="Size">Size once decompressed.</param>
/// <param name="StoredSize">Bytes occupied in the archive.</param>
public sealed record ArchiveEntry(int Index, string Name, long Offset, int Size, int StoredSize)
{
    /// <summary>True when the stored bytes are raw DEFLATE that expands to <see cref="Size"/>.</summary>
    public bool IsCompressed => StoredSize != 0 && StoredSize != Size;
}

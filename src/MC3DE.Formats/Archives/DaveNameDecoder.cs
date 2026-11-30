using System.Text;

namespace MC3DE.Formats.Archives;

/// <summary>
/// Decodes the 6-bit packed names of a "Dave" archive.
/// Ported from the game's decoder (SLES_537.17, FUN_004fa0d0).
/// </summary>
/// <remarks>
/// Each name starts byte-aligned at its directory entry's name offset and is a little-endian
/// bit stream of 6-bit codes, each an index into <see cref="Alphabet"/> (0 ends the name).
/// If the first code is 56 or more, the name shares a prefix with the previous directory entry:
/// <c>prefixLength = (code0 - 56) | (code1 &amp; 0x1F) &lt;&lt; 3</c>, and the name's own characters
/// start at bit 12.
/// </remarks>
public static class DaveNameDecoder
{
    /// <summary>Character table at 0x619F88 in the executable. Index 0 terminates a name.</summary>
    public const string Alphabet = "\0 #$()-./?0123456789_abcdefghijklmnopqrstuvwxyz~";

    private const int PrefixMarker = 0x38;

    /// <param name="table">The archive's name table.</param>
    /// <param name="offset">Byte offset of this entry's name.</param>
    /// <param name="previousName">Decoded name of the previous directory entry (null for the first).</param>
    public static string Decode(ReadOnlySpan<byte> table, int offset, string? previousName)
    {
        var sb = new StringBuilder();
        int bit = 0;
        int code0 = ReadCode(table, offset, bit);

        if (code0 >= PrefixMarker)
        {
            if (previousName is null)
                throw new InvalidDataException($"Name at 0x{offset:X} references a previous name, but it is the first entry.");
            int code1 = ReadCode(table, offset, 6);
            int prefix = (code0 - PrefixMarker) | (code1 & 0x1F) << 3;
            if (prefix > previousName.Length)
                throw new InvalidDataException($"Name at 0x{offset:X}: prefix {prefix} is longer than the previous name.");
            sb.Append(previousName, 0, prefix);
            bit = 12;
        }

        while (true)
        {
            int code = ReadCode(table, offset, bit);
            if (code == 0) return sb.ToString();
            if (code >= Alphabet.Length)
                throw new InvalidDataException($"Name at 0x{offset:X}: invalid character code {code}.");
            sb.Append(Alphabet[code]);
            bit += 6;
        }
    }

    private static int ReadCode(ReadOnlySpan<byte> table, int offset, int bit)
    {
        int b = offset + (bit >> 3);
        if (b >= table.Length)
            throw new InvalidDataException($"Name at 0x{offset:X} runs past the end of the name table.");
        int value = table[b] | (b + 1 < table.Length ? table[b + 1] << 8 : 0);
        return (value >> (bit & 7)) & 0x3F;
    }
}

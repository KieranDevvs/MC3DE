using System.Buffers.Binary;
using System.Text;

namespace MC3DE.Formats.Text;

/// <summary>One localised string: the text, the font it is drawn with, and the per-entry values around it.</summary>
/// <param name="Style">u16 after the hash (1, 15, 19, … ; meaning not traced).</param>
/// <param name="ScaleX">f32 (1.0 in every entry seen).</param>
/// <param name="ScaleY">f32 (1.0 in every entry seen).</param>
public sealed record LocalisedString(string Text, string Font, ushort Style, float ScaleX, float ScaleY);

/// <summary>
/// String tables (<c>fonts/*.strtbl</c>, 9 files: mcstrings01/02/04/08 and their _pal copies, mcloadstrings).
/// <code>
/// u32 n (10)                                 language slots: 0 en, 1 es, 2 fr, 3 de, 4 it, 5 pt (= the jp block),
/// u32 offset[n]                              6 jp; 7..9 (zh, ko, no) point at the end of the file (no strings)
/// u32 0x200, u32 keyCount, keyCount x { u32 len, char[len], NUL }   the string ids
/// per language block: u32 count, count x { u32 hash, u16 style, u32 fontLen, char[fontLen],
///                                           u32 textLen, char16[textLen] (incl. NUL), f32, f32, u16 }
/// </code>
/// The hash is Jenkins one-at-a-time over the key's bytes, case-sensitive (all 1,841 keys of mcstrings01 match).
/// </summary>
public sealed class StringTable
{
    /// <summary>The game's language order (names listed at 0x647DEA): English, Spanish, French, German, Italian,
    /// Portuguese, Japanese, Chinese, Korean, Norwegian. The Portuguese slot shares the Japanese block; the last three
    /// are empty.</summary>
    public static readonly string[] LanguageCodes = ["en", "es", "fr", "de", "it", "pt", "jp", "zh", "ko", "no"];

    public IReadOnlyList<string> Keys { get; }
    /// <summary>Per language slot: hash → string (empty for slots without a block).</summary>
    public IReadOnlyList<IReadOnlyDictionary<uint, LocalisedString>> Languages { get; }

    private StringTable(IReadOnlyList<string> keys, IReadOnlyList<IReadOnlyDictionary<uint, LocalisedString>> languages)
    {
        Keys = keys;
        Languages = languages;
    }

    public static uint Hash(string key)
    {
        uint h = 0;
        foreach (byte c in Encoding.ASCII.GetBytes(key))
        {
            h += c;
            h += h << 10;
            h ^= h >> 6;
        }
        h += h << 3;
        h ^= h >> 11;
        h += h << 15;
        return h;
    }

    /// <summary>The text for <paramref name="key"/> in language slot <paramref name="language"/>, if present.</summary>
    public string? Get(string key, int language = 0) =>
        language < Languages.Count && Languages[language].TryGetValue(Hash(key), out var s) ? s.Text : null;

    public static StringTable Read(byte[] d)
    {
        uint U(int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
        int n = (int)U(0);
        if (n is < 1 or > 64) throw new InvalidDataException("Not a string table.");
        var offsets = Enumerable.Range(0, n).Select(i => (int)U(4 + 4 * i)).ToArray();
        int o = 4 + 4 * n + 4;
        int keyCount = (int)U(o);
        o += 4;
        var keys = new List<string>(keyCount);
        for (int i = 0; i < keyCount; i++)
        {
            int len = (int)U(o);
            keys.Add(Encoding.ASCII.GetString(d, o + 4, len));
            o += 4 + len + 1;
        }
        var blocks = new Dictionary<int, IReadOnlyDictionary<uint, LocalisedString>>();
        var languages = new List<IReadOnlyDictionary<uint, LocalisedString>>();
        foreach (int start in offsets)
        {
            if (!blocks.TryGetValue(start, out var block))
            {
                var map = new Dictionary<uint, LocalisedString>();
                if (start + 4 <= d.Length)
                {
                    int count = (int)U(start);
                    int p = start + 4;
                    for (int i = 0; i < count; i++)
                    {
                        uint hash = U(p);
                        ushort style = BinaryPrimitives.ReadUInt16LittleEndian(d.AsSpan(p + 4));
                        p += 6;
                        int fontLen = (int)U(p);
                        string font = Encoding.ASCII.GetString(d, p + 4, fontLen);
                        p += 4 + fontLen;
                        int textLen = (int)U(p);
                        string text = Encoding.Unicode.GetString(d, p + 4, 2 * textLen).TrimEnd('\0');
                        p += 4 + 2 * textLen;
                        float sx = BitConverter.ToSingle(d, p), sy = BitConverter.ToSingle(d, p + 4);
                        p += 10;
                        map[hash] = new LocalisedString(text, font, style, sx, sy);
                    }
                }
                blocks[start] = block = map;
            }
            languages.Add(block);
        }
        return new StringTable(keys, languages);
    }
}

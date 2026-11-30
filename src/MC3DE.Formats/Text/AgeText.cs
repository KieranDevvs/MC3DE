using System.Globalization;
using System.Text;

namespace MC3DE.Formats.Text;

/// <summary>
/// Tokenizer and tree for the engine's text asset syntax (.mesh, .type, .skel):
/// whitespace-separated tokens, <c>{ }</c> groups, and "quoted strings".
/// A file becomes a <see cref="AgeBlock"/>: a list of items, each a token or a nested block.
/// </summary>
public static class AgeText
{
    public static AgeBlock Parse(string text)
    {
        var tokens = Tokenize(text);
        int pos = 0;
        var root = ParseItems(tokens, ref pos, topLevel: true);
        return root;
    }

    public static AgeBlock Parse(byte[] data) => Parse(Encoding.ASCII.GetString(data));

    private static AgeBlock ParseItems(List<string> tokens, ref int pos, bool topLevel)
    {
        var items = new List<object>();
        while (pos < tokens.Count)
        {
            string t = tokens[pos++];
            if (t == "{") items.Add(ParseItems(tokens, ref pos, topLevel: false));
            else if (t == "}")
            {
                if (topLevel) throw new InvalidDataException("Unbalanced '}'.");
                return new AgeBlock(items);
            }
            else items.Add(t);
        }
        if (!topLevel) throw new InvalidDataException("Missing '}'.");
        return new AgeBlock(items);
    }

    private static List<string> Tokenize(string text)
    {
        var tokens = new List<string>();
        int i = 0;
        while (i < text.Length)
        {
            char c = text[i];
            if (char.IsWhiteSpace(c)) { i++; continue; }
            if (c is '{' or '}') { tokens.Add(c.ToString()); i++; continue; }
            if (c == '"')
            {
                int end = text.IndexOf('"', i + 1);
                if (end < 0) throw new InvalidDataException("Unterminated string.");
                tokens.Add(text[(i + 1)..end]);
                i = end + 1;
                continue;
            }
            int start = i;
            while (i < text.Length && !char.IsWhiteSpace(text[i]) && text[i] is not ('{' or '}')) i++;
            tokens.Add(text[start..i]);
        }
        return tokens;
    }
}

/// <summary>A <c>{ }</c> group: an ordered list of tokens (string) and nested blocks.</summary>
public sealed class AgeBlock(List<object> items)
{
    public IReadOnlyList<object> Items { get; } = items;

    /// <summary>Sequential reader over this block's items.</summary>
    public AgeReader Reader() => new(this);
}

/// <summary>Cursor over a block's items with typed reads.</summary>
public sealed class AgeReader(AgeBlock block)
{
    private int _pos;

    public bool AtEnd => _pos >= block.Items.Count;
    public object Peek() => block.Items[_pos];
    public bool PeekIsBlock => !AtEnd && block.Items[_pos] is AgeBlock;

    public string Token()
    {
        if (AtEnd) throw new InvalidDataException("Unexpected end of block.");
        return block.Items[_pos++] as string ?? throw new InvalidDataException("Expected a token, found a block.");
    }

    public AgeBlock Block()
    {
        if (AtEnd) throw new InvalidDataException("Unexpected end of block.");
        return block.Items[_pos++] as AgeBlock ?? throw new InvalidDataException($"Expected '{{', found '{block.Items[_pos - 1]}'.");
    }

    public int Int() => int.Parse(Token(), CultureInfo.InvariantCulture);
    public float Float() => float.Parse(Token(), CultureInfo.InvariantCulture);

    public void Expect(string token)
    {
        var t = Token();
        if (!t.Equals(token, StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException($"Expected '{token}', found '{t}'.");
    }

    /// <summary>Skips a block if one follows (e.g. optional data after a count).</summary>
    public void SkipBlockIfPresent() { if (PeekIsBlock) _pos++; }
}

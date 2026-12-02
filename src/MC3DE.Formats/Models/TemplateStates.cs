namespace MC3DE.Formats.Models;

/// <summary>
/// The render states of a `.shadert` template's PS2 section (first pass only), as the template parser FUN_002B0AC0
/// compiles them (city.md "Compiled render states").
/// <para>`ps2blend A B C D FIX` (0x2B0FF0) picks each operand with FUN_002AFFE0, which returns the first list entry (0)
/// when the word matches nothing: A / B / D from { Cs 0, Cd 1, 0 2 }, C from { As 0, Ad 1, FIX 2 }; FIX is an
/// integer. The state (3) is A | B &lt;&lt; 2 | C &lt;&lt; 4 | D &lt;&lt; 6 | FIX &lt;&lt; 8 | 0x10000, i.e. the GS ALPHA
/// register (A − B)·C + D. So `ambient_body`'s `Cd Cs 0 As 0` is A = Cd, B = Cs, C = As (`0` falls back), D = Cs
/// (`As` falls back): (Cd − Cs)·As + Cs.</para>
/// </summary>
public sealed class TemplateStates
{
    public enum Colour { Cs = 0, Cd = 1, Zero = 2 }
    public enum Alpha { As = 0, Ad = 1, Fix = 2 }

    /// <summary>The template has more than one pass (`nextpass`).</summary>
    public bool MultiPass { get; private init; }
    /// <summary>`alphafunc` word, lower case, or null.</summary>
    public string? AlphaFunc { get; private init; }
    /// <summary>`ps2blend` operands, or null when the template sets no raw blend.</summary>
    public (Colour A, Colour B, Alpha C, Colour D, int Fix)? Blend { get; private init; }
    /// <summary>`texcombine` word, lower case, or null.</summary>
    public string? TexCombine { get; private init; }

    public static TemplateStates Parse(string text)
    {
        int ps2 = text.IndexOf("#if PS2", StringComparison.Ordinal);
        if (ps2 < 0) return new TemplateStates();
        int end = text.IndexOf("#else", ps2, StringComparison.Ordinal);
        string section = end < 0 ? text[ps2..] : text[ps2..end];
        bool multi = false;
        string? alphaFunc = null, texCombine = null;
        (Colour, Colour, Alpha, Colour, int)? blend = null;
        foreach (var raw in section.Split('\n'))
        {
            string line = raw.Trim();
            int comment = line.IndexOf(';');
            if (comment >= 0) line = line[..comment].Trim();
            var w = line.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
            if (w.Length == 0) continue;
            if (w[0] == "nextpass") { multi = true; break; }
            if (w[0] == "alphafunc" && w.Length > 1) alphaFunc = w[1].ToLowerInvariant();
            if (w[0] == "texcombine" && w.Length > 1) texCombine = w[1].ToLowerInvariant();
            if (w[0] == "ps2blend" && w.Length > 4)
                blend = (PickColour(w[1]), PickColour(w[2]), PickAlpha(w[3]), PickColour(w[4]), w.Length > 5 && int.TryParse(w[5], out int f) ? f : 0);
        }
        return new TemplateStates { MultiPass = multi, AlphaFunc = alphaFunc, Blend = blend, TexCombine = texCombine };
    }

    private static Colour PickColour(string w) => w switch { "Cd" => Colour.Cd, "0" => Colour.Zero, _ => Colour.Cs };
    private static Alpha PickAlpha(string w) => w switch { "Ad" => Alpha.Ad, "FIX" => Alpha.Fix, _ => Alpha.As };

    /// <summary>
    /// True when the single pass writes Cs with no alpha test: `alphafunc always` and a raw blend that reduces to Cs,
    /// either for any source alpha ((A − B) = 0 or C = FIX with FIX 0, and D = Cs) or, when every vertex of the
    /// material has (near) zero alpha and the texture is modulated (As = At · Av ≈ 0), for C = As with D = Cs. The
    /// traffic shells (`ambient_body`) mix alpha 0 and 0.0039 vertices (threshold 1/128, one PS2 unit); the dropped (Cd − Cs)·As term is at most
    /// 1/128 of the difference.
    /// </summary>
    public bool IsOpaque(bool vertexAlphaZero)
    {
        if (MultiPass || AlphaFunc != "always" || Blend is not { } b || b.D != Colour.Cs) return false;
        if (b.A == b.B || (b.C == Alpha.Fix && b.Fix == 0)) return true;
        return b.C == Alpha.As && vertexAlphaZero && TexCombine is "modulate" or "modulate2x";
    }
}

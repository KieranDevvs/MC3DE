namespace MC3DE.Formats.Animation;

/// <summary>One row of a pedestrian animation list: the animation slot's type name and its `ped/anim` clip.</summary>
public sealed record PedAnimEntry(string Type, string File, bool Transformed, bool Loop, bool Lateral);

/// <summary>
/// `tune/ped/&lt;city&gt;/*.cal` (FUN_00462110): a header line, then per row the type name, the clip name and the words
/// `Transformed`, `Loop`, `Lateral`, each flag set when the word is not `no` (FUN_00462BF8). `.cagl` (FUN_00462608):
/// `AnimationGroup`, then the `.cal` names loaded in turn.
/// </summary>
public static class PedAnimList
{
    public static IReadOnlyList<PedAnimEntry> ReadCal(string text)
    {
        var rows = new List<PedAnimEntry>();
        foreach (var line in text.Split('\n').Skip(1))
        {
            var w = line.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
            if (w.Length == 0) continue;
            if (w.Length != 5) throw new InvalidDataException($"cal row has {w.Length} fields: {line.Trim()}");
            static bool Set(string s) => !s.Equals("no", StringComparison.OrdinalIgnoreCase);
            rows.Add(new PedAnimEntry(w[0], w[1], Set(w[2]), Set(w[3]), Set(w[4])));
        }
        return rows;
    }

    public static IReadOnlyList<string> ReadGroup(string text)
    {
        var w = text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
        if (w.Length == 0 || w[0] != "AnimationGroup") throw new InvalidDataException("not an AnimationGroup");
        return w.Skip(1).ToArray();
    }
}

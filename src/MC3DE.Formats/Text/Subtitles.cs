using System.Text;

namespace MC3DE.Formats.Text;

/// <summary>One subtitle line: shown from <see cref="Start"/> to <see cref="End"/> seconds.</summary>
/// <param name="Text">Per language in the file's column order: English, French, German, Italian, Spanish.</param>
/// <param name="Thought">Column 6 == "TRUE": drawn in the "Thought Color" instead of the "Talk Color".</param>
public sealed record SubtitleLine(float Start, float End, IReadOnlyList<string> Text, bool Thought);

/// <summary>
/// Subtitle tracks (<c>tune/subtitle/{story,reward,tutorial,tokyotut}/*.csv</c>, 524 files), parsed as by
/// FUN_005A0070. Columns: <c>Time Code, English, French, German, Italian, Spanish, thought, end time</c>; the first
/// line is a header. Times are seconds, or <c>?MM:SS:ff</c>-style codes of 11 characters (minutes·60 + seconds).
/// Control rows by their English text: "time correction" adds its time to every later line; "position" sets the box
/// position (time column, end column) and "size" its size (both screen fractions, e.g. 0.085, 0.8 and 0.85, 0.15).
/// Text is Windows-1252.
/// </summary>
public sealed record SubtitleTrack(IReadOnlyList<SubtitleLine> Lines, (float X, float Y)? Position, (float W, float H)? Size)
{
    public static readonly string[] Languages = ["en", "fr", "de", "it", "es"];

    public static SubtitleTrack Read(byte[] data)
    {
        string text = Encoding.Latin1.GetString(data);
        var lines = new List<SubtitleLine>();
        (float, float)? position = null, size = null;
        float correction = 0;
        bool header = true;
        foreach (var raw in text.Split('\n'))
        {
            string row = raw.TrimEnd('\r');
            if (header) { header = false; continue; }
            if (row.Length == 0) continue;
            var f = SplitCsv(row);
            while (f.Count < 8) f.Add("");
            float start = Time(f[0]), end = Time(f[7]);
            switch (f[1])
            {
                case "time correction": correction += start; break;
                case "position": position = (start, end); break;
                case "size": size = (start, end); break;
                default:
                    lines.Add(new SubtitleLine(start + correction, end + correction, f.GetRange(1, 5), f[6] == "TRUE"));
                    break;
            }
        }
        return new SubtitleTrack(lines, position, size);
    }

    private static float Time(string s)
    {
        s = s.Trim();
        int colon = s.IndexOf(':');
        if (colon < 0) return float.TryParse(s, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out var v) ? v : 0;
        // FUN_005A0070: the field must be 11 characters; minutes are the 2 digits after the first ':' and seconds
        // the next field with its following ':' read as '.'.
        if (s.Length != 11) return 0;
        string min = s.Substring(colon + 1, 2), sec = s.Substring(colon + 4).Replace(':', '.');
        return float.Parse(min, System.Globalization.CultureInfo.InvariantCulture) * 60 +
               float.Parse(sec, System.Globalization.CultureInfo.InvariantCulture);
    }

    private static List<string> SplitCsv(string row)
    {
        var fields = new List<string>();
        var sb = new StringBuilder();
        bool quoted = false;
        for (int i = 0; i < row.Length; i++)
        {
            char c = row[i];
            if (quoted)
            {
                if (c == '"' && i + 1 < row.Length && row[i + 1] == '"') { sb.Append('"'); i++; }
                else if (c == '"') quoted = false;
                else sb.Append(c);
            }
            else if (c == '"') quoted = true;
            else if (c == ',') { fields.Add(sb.ToString()); sb.Clear(); }
            else sb.Append(c);
        }
        fields.Add(sb.ToString());
        return fields;
    }
}

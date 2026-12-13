using System.Text.RegularExpressions;

namespace MC3DE.Formats.Tests;

/// <summary>
/// docs/port-checklist.md carries a "**Progress: done / total items checked (n%)**" line. This keeps it in step
/// with the boxes, counted the way tools/port-progress.ps1 counts them: every "- [ ]" / "- [x]" item under a
/// "## " section.
/// </summary>
public class ChecklistProgressTests
{
    [Fact]
    public void Progress_line_matches_the_boxes()
    {
        var path = FindChecklist();
        if (path is null)
            return; // Not running from a repository checkout.

        int done = 0, total = 0;
        var inSection = false;
        string? progress = null;
        foreach (var line in File.ReadLines(path))
        {
            if (line.StartsWith("## "))
                inSection = true;
            else if (line.StartsWith("**Progress: "))
                progress = line;
            else if (inSection && Regex.Match(line, @"^\s*- \[( |x)\] \S") is { Success: true } m)
            {
                total++;
                if (m.Groups[1].Value == "x")
                    done++;
            }
        }

        var percent = (int)Math.Round(100.0 * done / Math.Max(1, total), MidpointRounding.ToEven);
        var expected = $"**Progress: {done} / {total} items checked ({percent}%)**";
        Assert.True(progress == expected,
            $"docs/port-checklist.md says \"{progress}\" but the boxes give \"{expected}\". " +
            "Run ./tools/port-progress.ps1 -Update.");
    }

    private static string? FindChecklist()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
        {
            var candidate = Path.Combine(dir.FullName, "docs", "port-checklist.md");
            if (File.Exists(candidate))
                return candidate;
        }
        return null;
    }
}

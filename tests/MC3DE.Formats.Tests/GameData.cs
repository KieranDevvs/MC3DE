namespace MC3DE.Formats.Tests;

/// <summary>Locates the extracted disc (repo-root/game). Tests that need it skip when it is missing.</summary>
public static class GameData
{
    public static readonly string? Root = Find();

    public static string PathOf(string file) => System.IO.Path.Combine(Root!, file);

    private static string? Find()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
        {
            var candidate = System.IO.Path.Combine(dir.FullName, "game");
            if (File.Exists(System.IO.Path.Combine(candidate, "SYSTEM.CNF")))
                return candidate;
        }
        return null;
    }
}

/// <summary>A fact that is skipped when the extracted game data is not available.</summary>
public sealed class GameFactAttribute : FactAttribute
{
    public GameFactAttribute()
    {
        if (GameData.Root is null)
            Skip = "Extracted game data not found (expected <repo>/game). See README.";
    }
}

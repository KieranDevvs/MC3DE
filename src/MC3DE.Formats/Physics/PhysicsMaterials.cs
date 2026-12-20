using System.Text;

namespace MC3DE.Formats.Physics;

/// <summary>
/// The global physics materials behind the bounds' ids. The manager makes <c>default</c> itself in slot 0
/// (FUN_003A9528 → FUN_003A3B08, count 1), then loads <c>physicslib/physicslist.txt</c> in order (FUN_003A9628): a new
/// name takes the next slot and <c>default</c>'s own file is not applied (city.md "Surfaces"). An id out of range is slot 0
/// (FUN_003A3FD8).
/// </summary>
public static class PhysicsMaterials
{
    public const string ListPath = "physicslib/physicslist.txt";

    /// <summary>The material names by global id, from the bytes of <c>physicslist.txt</c>.</summary>
    public static string[] Names(ReadOnlySpan<byte> list)
    {
        var names = new List<string> { "default" };
        foreach (var line in Encoding.ASCII.GetString(list).Split('\n'))
        {
            string name = line.Trim();
            if (name.Length > 0 && !names.Contains(name, StringComparer.OrdinalIgnoreCase)) names.Add(name);
        }
        return [.. names];
    }
}

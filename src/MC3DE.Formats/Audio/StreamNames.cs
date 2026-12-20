using System.Text;
using MC3DE.Formats.Archives;

namespace MC3DE.Formats.Audio;

/// <summary>
/// STREAMS.DAT names. The archive stores only a 32-bit hash per stream; the game hashes the path plus ".rsm" with
/// <see cref="Hash"/> (EE function FUN_004F9298, binary search FUN_004F9318). The paths come from the playlists
/// (<c>tune/audio/playlist/**.play</c>: "num_songs: n" then one path per line, e.g. <c>music\Techno\Artist_Song</c>),
/// which name 1,771 of the 2,213 streams (all music, ambiences, engine revs and most speech).
/// </summary>
public static class StreamNames
{
    /// <summary>h = rotl(h, 1) + c * i over the upper-cased path with '\' -> '/', i counting from 1.</summary>
    public static uint Hash(string path)
    {
        uint h = 0;
        int i = 1;
        foreach (byte b in Encoding.Latin1.GetBytes(path))
        {
            int c = (sbyte)b;
            if (b is >= 0x61 and <= 0x7A) c = b - 0x20;
            else if (b == 0x5C) c = 0x2F;
            h = ((h << 1) | (h >> 31)) + (uint)(c * i);
            i++;
        }
        return h;
    }

    /// <summary>The vehicle class names (DAT_00619A40): FUN_00332090 plays <c>garage/&lt;class&gt;</c>. No stream for dirtbike / atv.</summary>
    public static readonly string[] VehicleClasses =
        ["culture", "suv", "performance", "luxury", "muscle", "chopper", "sportbike", "dirtbike", "atv", "copcar", "copbike"];

    /// <summary>Stream path (without ".rsm") by hash: every playlist in ASSETS.DAT and the garage's drive-outs.</summary>
    public static Dictionary<uint, string> FromPlaylists(IGameArchive assets)
    {
        var names = new Dictionary<uint, string>();
        foreach (var e in assets.Entries.Where(e => e.Name.StartsWith("tune/audio/playlist/", StringComparison.OrdinalIgnoreCase) && e.Name.EndsWith(".play", StringComparison.OrdinalIgnoreCase)))
            foreach (var path in ReadPlaylist(assets.Read(e)))
                names.TryAdd(Hash(path + ".rsm"), path);
        foreach (var name in VehicleClasses)
            names.TryAdd(Hash($"garage/{name}.rsm"), $"garage/{name}");
        return names;
    }

    /// <summary>The stream paths of a .play file.</summary>
    public static IReadOnlyList<string> ReadPlaylist(byte[] data) =>
        Encoding.Latin1.GetString(data).Split('\n').Skip(1).Select(l => l.Trim()).Where(l => l.Length > 0).ToList();
}

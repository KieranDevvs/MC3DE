using MC3DE.Formats.Archives;

namespace MC3DE.Formats.Tests;

/// <summary>Checks against the real disc. Skipped when the extracted game is not present.</summary>
public class GameArchiveTests
{
    [GameFact]
    public void Assets_names_decode_and_are_sorted()
    {
        using var a = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        Assert.Equal(18_416, a.Entries.Count);
        Assert.Equal("anim/", a.Entries[0].Name);
        Assert.Equal("xboxrscdone.txt", a.Entries[^1].Name);
        var names = a.Entries.Select(e => e.Name).ToList();
        Assert.Equal(names.Order(StringComparer.Ordinal), names);
    }

    [GameFact]
    public void Every_dave_archive_opens()
    {
        foreach (var (file, count) in new[] { ("ASSETS.DAT", 18_416), ("TEXTURE.DAT", 268), ("BANKS.DAT", 283) })
        {
            using var a = GameArchive.Open(GameData.PathOf(file));
            Assert.Equal(count, a.Entries.Count);
            Assert.All(a.Entries, e => Assert.False(string.IsNullOrEmpty(e.Name)));
        }
    }

    [GameFact]
    public void Streams_is_a_hash_archive()
    {
        using var a = GameArchive.Open(GameData.PathOf("STREAMS.DAT"));
        Assert.IsType<HashArchive>(a);
        Assert.Equal(2_213, a.Entries.Count);
    }

    [GameFact]
    public void Every_compressed_asset_inflates_to_its_size()
    {
        using var a = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var compressed = a.Entries.Where(e => e.IsCompressed).ToList();
        Assert.Equal(15_476, compressed.Count);
        Parallel.ForEach(compressed, e => Assert.Equal(e.Size, a.Read(e).Length));
    }

    [GameFact]
    public void Duplicate_names_have_identical_content()
    {
        using var a = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var groups = a.Entries.GroupBy(e => e.Name).Where(g => g.Count() > 1).ToList();
        Assert.Equal(710, groups.Count);
        Parallel.ForEach(groups, g =>
        {
            var first = a.Read(g.First());
            foreach (var other in g.Skip(1))
                Assert.True(first.AsSpan().SequenceEqual(a.Read(other)), $"{g.Key}: copy #{other.Index} differs");
        });
    }

    [GameFact]
    public void Entries_fit_inside_their_archive()
    {
        foreach (var file in new[] { "ASSETS.DAT", "TEXTURE.DAT", "BANKS.DAT", "STREAMS.DAT" })
        {
            long length = new FileInfo(GameData.PathOf(file)).Length;
            using var a = GameArchive.Open(GameData.PathOf(file));
            Assert.All(a.Entries, e => Assert.InRange(e.Offset + Math.Max(e.StoredSize, 0), 0, length));
        }
    }
}

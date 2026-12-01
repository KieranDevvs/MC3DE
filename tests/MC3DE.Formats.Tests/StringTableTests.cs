using MC3DE.Formats.Archives;
using MC3DE.Formats.Text;

namespace MC3DE.Formats.Tests;

public class StringTableTests
{
    [Fact]
    public void Hash_is_jenkins_one_at_a_time()
    {
        // Known one-at-a-time value for "a".
        Assert.Equal(0xCA2E9442u, StringTable.Hash("a"));
    }

    [GameFact]
    public void Main_string_table_resolves_every_key_in_five_languages()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var table = StringTable.Read(assets.Read(assets.Entries.First(e => e.Name == "fonts/mcstrings01.strtbl")));
        Assert.Equal(1841, table.Keys.Count);
        Assert.Equal(10, table.Languages.Count);
        Assert.All(table.Keys, k => Assert.NotNull(table.Get(k)));
        Assert.Equal("You Win!", table.Get("you win"));
        Assert.Equal("Du hast gewonnen!", table.Get("you win", 3));
        Assert.Empty(table.Languages[7]);
    }
}

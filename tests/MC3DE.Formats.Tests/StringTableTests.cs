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

public class FontTexTests
{
    [GameFact]
    public void Every_font_parses_and_arial12_has_two_pages()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var fonts = assets.Entries.Where(e => e.Name.EndsWith(".fonttex")).DistinctBy(e => e.Name).ToList();
        Assert.Equal(24, fonts.Count);
        foreach (var e in fonts) FontTex.Read(assets.Read(e));
        var arial = FontTex.Read(assets.Read(fonts.First(e => e.Name == "fonts/arial12.fonttex")));
        Assert.Equal(171, arial.Glyphs.Count);
        Assert.Equal(2, arial.PageCount);
        var bang = arial.Glyphs.First(g => g.Char == '!');
        Assert.Equal((0, (byte)0, (byte)0, (byte)5, (byte)14), (bang.Page, bang.X, bang.Y, bang.Width, bang.Height));
        Assert.Equal(1, arial.Glyphs[0x58].Page);
    }
}

public class SubtitleTests
{
    [GameFact]
    public void Story_intro_subtitles_parse_with_position_and_size()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var track = SubtitleTrack.Read(assets.Read(assets.Entries.First(e => e.Name == "tune/subtitle/story/saponint.csv")));
        Assert.Equal((0.085f, 0.8f), track.Position);
        Assert.Equal((0.85f, 0.15f), track.Size);
        var first = track.Lines[0];
        Assert.Equal((9.5f, 15f), (first.Start, first.End));
        Assert.StartsWith("I been working on her for months.", first.Text[0]);
        Assert.False(first.Thought);
        // Every subtitle file parses.
        foreach (var e in assets.Entries.Where(e => e.Name.StartsWith("tune/subtitle/") && e.Name.EndsWith(".csv")).DistinctBy(e => e.Name))
            SubtitleTrack.Read(assets.Read(e));
    }
}

using MC3DE.Formats.Ps2;

namespace MC3DE.Formats.Tests;

public class Ps2IconTests
{
    [Fact]
    public void Extracted_icons_decode()
    {
        var dir = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets", "psx2icon");
        if (!Directory.Exists(dir)) return;
        foreach (var f in Directory.GetFiles(dir, "*.psi"))
        {
            var icon = Ps2Icon.Read(File.ReadAllBytes(f));
            Assert.Equal(1, icon.Shapes);
            Assert.Equal(276, icon.Uvs.Count);
            Assert.Equal(128 * 128 * 4, icon.TextureRgba.Length);
        }
    }
}

public class Ps2IconSysTests
{
    [Fact]
    public void Disc_icon_sys_matches_the_game_lighting()
    {
        var path = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets", "psx2icon", "icon.sys");
        if (!File.Exists(path)) return;
        var disc = Ps2IconSys.Read(File.ReadAllBytes(path));
        var game = Ps2IconSys.Game();
        Assert.Equal(game.BackgroundAlpha, disc.BackgroundAlpha);
        Assert.Equal(game.LightDirections, disc.LightDirections);
        Assert.Equal(game.LightColours, disc.LightColours);
        Assert.Equal(game.Ambient, disc.Ambient);
        Assert.Equal(["iconview.ico", "iconcopy.ico", "icondel.ico"], disc.IconFiles);
        Assert.Equal(30, disc.Title.Length);
    }
}

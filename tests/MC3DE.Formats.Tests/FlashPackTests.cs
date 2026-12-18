using MC3DE.Formats.Archives;
using MC3DE.Formats.Ps2;

namespace MC3DE.Formats.Tests;

public class FlashPackTests
{
    [Theory]
    [InlineData(25.8f, "25.799999")]
    [InlineData(13.6f, "13.600000")]
    [InlineData(20.7f, "20.700001")]
    [InlineData(25f, "25")]
    public void Float_text_matches_the_movie_before_string_extraction(float value, string text)
        => Assert.Equal(text, FlashPlayer.ToText(value));

    [GameFact]
    public void Legal_screen_pack_reads_stage_characters_frames_and_bitmaps()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var pack = new FlashPack(assets.Read(assets.Entries.First(e => e.Name.Equals("flash/legal_en.pck", StringComparison.OrdinalIgnoreCase))));
        Assert.Equal(new[] { 0f, 640f, 0f, 480f }, pack.Stage);
        Assert.Equal(60f, pack.FrameRate);
        Assert.Equal(23, pack.Characters.Count);
        // The root's first frame: a do-action record, then character 1 placed at depth 1.
        var frame = pack.Frames(pack.Base)[0];
        Assert.Equal(3, frame[0].Kind);
        var place = pack.Place(frame[1].Address);
        Assert.Equal((1, 1), (place.Depth, place.CharacterId));
        // Bitmaps: the 128 × 128 PSMT8 star (swizzled, CSM1) and the 512 × 128 PSMT4 logo (linear nibbles).
        var star = pack.Bitmap(pack.Characters.First(c => c.Id == 5));
        Assert.Equal((128, 128, Psm.T8), (star.Width, star.Height, star.Psm));
        var logo = pack.Bitmap(pack.Characters.First(c => c.Id == 20));
        Assert.Equal((512, 128, Psm.T4), (logo.Width, logo.Height, logo.Psm));
        // The star's centre is white; the logo's corners are transparent.
        int centre = (64 * 128 + 64) * 4;
        Assert.True(star.Rgba[centre] > 200 && star.Rgba[centre + 1] > 200);
        Assert.Equal(0, logo.Rgba[3]);
    }

    [GameFact]
    public void Legal_screen_sprite_renders_its_shapes_and_bitmaps()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var pack = new FlashPack(assets.Read(assets.Entries.First(e => e.Name.Equals("flash/legal_en.pck", StringComparison.OrdinalIgnoreCase))));
        var raster = new FlashRaster(pack, 640, 480);
        raster.DrawSprite(pack.Characters.First(c => c.Id == 23).Address, -1, FlashRaster.Identity, []);
        byte[] Px(int x, int y) => raster.Rgba.AsSpan((y * 640 + x) * 4, 4).ToArray();
        // The black backdrop, the dark red tile grid, the white of the title logo and the R★ mark.
        Assert.Equal(new byte[] { 0, 0, 0, 255 }, Px(5, 5));
        Assert.True(Px(320, 300) is [> 30, < 10, < 10, 255]);
        Assert.True(Px(150, 92) is [> 240, > 240, > 240, 255]);
        Assert.True(Px(592, 286) is [> 150, > 150, > 150, 255]);
        // The legal text: grey glyphs (0xFF999999) from the font's 280-twip page (swizzled PSMT4).
        Assert.Equal(new byte[] { 153, 153, 153, 255 }, Px(100, 279));
    }

    [GameFact]
    public void Legal_screen_scripts_disassemble()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var pack = new FlashPack(assets.Read(assets.Entries.First(e => e.Name.Equals("flash/legal_en.pck", StringComparison.OrdinalIgnoreCase))));
        var scripts = FlashScript.All(pack).ToList();
        var (label, code) = scripts[0];
        Assert.Equal("root frame 0", label);
        var lines = FlashScript.Disassemble(pack, code);
        Assert.StartsWith("0002 ConstantPool c0=\"_global\", c1=\"StartOfTransitionOut\"", lines[0]);
        Assert.Equal("004E Stop", lines[1]);
        Assert.Contains("0055 Push \"StartOfTransitionOut\", 0", lines);
        // The legal clip's per-frame event (CLIP_FRAME, bit 2), named "legal".
        Assert.Contains(scripts, s => s.Label == "root frame 0 clip depth 2 \"legal\" events 0x2");
    }

    [GameFact]
    public void Legal_screen_plays_its_scripts_onto_the_stage()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var pack = new FlashPack(assets.Read(assets.Entries.First(e => e.Name.Equals("flash/legal_en.pck", StringComparison.OrdinalIgnoreCase))));
        var player = new FlashPlayer(pack);
        // The root's frame script zeroes the transition flags; the "legal" clip (placed at +700 px) moves itself to
        // _x -700 on its first frame event and fades in by 4 per frame.
        Assert.Equal(0f, FlashPlayer.ToFloat(player.Global.Get("StartOfTransitionOut")));
        for (int i = 0; i < 60; i++) player.Tick();
        var legal = (FlashClip)player.Root.Get("legal")!;
        Assert.Equal(-700f, legal.X);
        var raster = new FlashRaster(pack, 640, 480);
        raster.DrawClip(player.Root);
        byte[] Px(int x, int y) => raster.Rgba.AsSpan((y * 640 + x) * 4, 4).ToArray();
        // The title logo on the stage (the clip still fading: alpha just under 255).
        Assert.True(Px(150, 92) is [> 200, > 200, > 200, > 240]);
    }
}

using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;
using MC3DE.Formats.Textures;

namespace MC3DE.Formats.Tests;

public class CityTests
{
    private const string City = "resources/city/atlanta_midnight_clear";

    [GameFact]
    public void City_meshes_materials_and_textures_resolve()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        using var texDat = GameArchive.Open(GameData.PathOf("TEXTURE.DAT"));
        var data = assets.Read(assets.Entries.First(e => e.Name == City + ".pck"));
        var pack = new PpfPack(texDat.Read(texDat.Entries.First(e => e.Name == City + ".ppf")));

        var headers = PckMesh.FindEmbedded(data);
        Assert.True(headers.Count > 1300, $"only {headers.Count} city meshes");

        var materials = new CityMaterials(data);
        Assert.Equal(18, materials.TableCount);

        var textures = CityTextures.Find(data).Where(t => t.Level == 0).ToList();
        Assert.Equal(3061, textures.Count);
        int decoded = 0;
        foreach (var t in textures)
        {
            try { CityTextures.DecodeRgba(data, t, pack); decoded++; }
            catch (InvalidDataException) { }
        }
        Assert.True(decoded >= 3000, $"only {decoded} textures decoded");

        // Every material ID used by a mesh resolves to a texture object for most meshes.
        int ids = 0, resolved = 0;
        foreach (int h in headers.Take(300))
            foreach (int id in materials.MaterialIds(h))
            {
                ids++;
                if (materials.TextureObject(id) >= 0) resolved++;
            }
        Assert.True(resolved > ids * 0.8, $"{resolved}/{ids} materials resolved");

        // Two-layer shaders: windows (layer via the second UV set) and tiled alpha-only detail.
        var shaders = Enumerable.Range(0, 1329).Select(materials.Shader).Where(s => s is not null).ToList();
        var detail = shaders.Where(s => s!.Kind == CityShaderKind.Detail).ToList();
        var windows = shaders.Where(s => s!.Kind == CityShaderKind.Window).ToList();
        Assert.True(detail.Count > 50 && windows.Count > 50, $"{detail.Count} detail, {windows.Count} window shaders");
        Assert.All(detail, s => Assert.InRange(s!.LayerScale.X, 1, 16));
        Assert.All(detail, s => Assert.True(s!.LayerTexture >= 0));
        Assert.All(windows, s => Assert.InRange(s!.Tint.X, 0, 1));
        var byOffset = textures.ToDictionary(t => t.ObjectOffset);
        var grain = CityTextures.DecodeRgba(data, byOffset[detail[0]!.LayerTexture], pack);
        Assert.True(Enumerable.Range(0, grain.Length / 4).All(i => grain[4 * i] == 0), "detail layer should be alpha-only");
    }

    /// <summary>
    /// Each of Atlanta, Detroit and San Diego has one `city_specular` named shader (the only class-2 template the
    /// packs never use is `city_window_daytime`): its SpecularMap comes from the second pass record, and the compiled
    /// states carry the template's base colours (pass 1 `c8` 7F 7F 7F 00, pass 2 `c8` FF FF FF 64: specularity
    /// 200 → (200 + 1) &gt;&gt; 1 = 100), which the exporter's tint (127 / 255, 100 / 128) encodes.
    /// </summary>
    [GameFact]
    public void Specular_shaders_have_their_reflection_map()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        foreach (var city in new[] { "atlanta", "detroit", "sd" })
        {
            var data = assets.Read(assets.Entries.First(e => e.Name == $"resources/city/{city}_midnight_clear.pck"));
            var materials = new CityMaterials(data);
            var specular = Enumerable.Range(0, 4096).Select(materials.Shader).Where(s => s?.Kind == CityShaderKind.Specular).Distinct().ToList();
            var s = Assert.Single(specular)!;
            Assert.True(s.LayerTexture >= 0 && s.LayerTexture != s.BaseTexture, city);
            Assert.Equal(100 / 128f, s.Tint.W);
            byte[] pass1 = [0xC8, 0x7F, 0x7F, 0x7F, 0x00], pass2 = [0xC8, 0xFF, 0xFF, 0xFF, 0x64];
            Assert.True(data.AsSpan().IndexOf(pass1) >= 0 && data.AsSpan().IndexOf(pass2) >= 0, city);
        }
    }

    /// <summary>Light cards (class 0x13) take their template's basecolor from the compiled state stream at +0x08.</summary>
    [GameFact]
    public void Light_cards_carry_their_basecolor_tint()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var data = assets.Read(assets.Entries.First(e => e.Name == "resources/prop/atlanta_midnight_clear_props.pck"));
        uint baseAddr = BitConverter.ToUInt32(data, 0);
        var materials = new CityMaterials(data, (int)(BitConverter.ToUInt32(data, 0x8C) - baseAddr + 0x80));
        var cards = Enumerable.Range(0, 4096).Select(materials.Shader).Where(s => s?.Kind == CityShaderKind.Card).ToList();
        Assert.NotEmpty(cards);
        var tints = cards.Select(s => s!.Tint).Distinct().ToList();
        // Atlanta's cards: (240, 240, 240, 0x36), (255, 255, 255, 0x4B) and (204, 63, 63, 0x66) among others.
        Assert.Contains(new System.Numerics.Vector4(240 / 255f, 240 / 255f, 240 / 255f, 0x36 / 128f), tints);
        Assert.Contains(new System.Numerics.Vector4(204 / 255f, 63 / 255f, 63 / 255f, 0x66 / 128f), tints);
        Assert.All(tints, t => Assert.InRange(t.W, 0, 1));
    }

    [Fact]
    public void Detail_bake_tiles_and_darkens()
    {
        var baseRgba = Enumerable.Repeat((byte)200, 2 * 2 * 4).ToArray();
        var detail = new byte[2 * 2 * 4];
        detail[3] = 255;                                    // texel (0,0) fully dark
        var (rgba, w, h) = CityShaderBake.Detail(baseRgba, 2, 2, detail, 2, 2, new System.Numerics.Vector2(2, 2));
        Assert.Equal((4, 4), (w, h));
        Assert.Equal(0, rgba[0]);                           // tile 1, texel (0,0)
        Assert.Equal(0, rgba[(0 * 4 + 2) * 4]);             // tile 2 repeats it
        Assert.Equal(200, rgba[(0 * 4 + 1) * 4]);
    }
}

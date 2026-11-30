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

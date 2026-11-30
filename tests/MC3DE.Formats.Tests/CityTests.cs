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
    }
}

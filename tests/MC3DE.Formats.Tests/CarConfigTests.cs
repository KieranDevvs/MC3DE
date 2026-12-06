using System.Text;
using System.Text.RegularExpressions;
using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;
using MC3DE.Formats.Vehicles;

namespace MC3DE.Formats.Tests;

public class CarConfigTests
{
    [Fact]
    public void Parses_wheel_fields()
    {
        var cfg = CarConfig.Read(Encoding.ASCII.GetBytes(
            "type: a\nCarCfg {\n  TypeName vp_test\t\n  Camber0 -2.500000 \n  TireWidth0 1 \n  RimSize0 18 \n  TireProfile0 6 \n  TireMdlIdx 5 \n  RimMdlIdx 136 \n}\n"));
        Assert.Equal("vp_test", cfg["TypeName"]);
        Assert.Equal(-2.5f, cfg.Float("Camber0"));
        Assert.Equal(21 * 0.0254f / 2, cfg.RimRadius(0), 5);
        Assert.Equal(0.215f, cfg.TyreWidth(0), 5);
        Assert.Equal(21 * 0.0254f / 0.782f, cfg.TyreDiameter(0), 5);
        Assert.Equal(5 * 8 + 6, cfg.TyreSlot(0));
        Assert.Equal(136, cfg.RimModel);
    }

    [GameFact]
    public void Stock_configs_pick_tyre_and_rim_slots_that_exist()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var tyres = loader.Ppf("resources/vehicle/tire.ppf");
        var rims = loader.Ppf("resources/vehicle/rim.ppf");
        int rimModels = Enumerable.Range(0, rims.Slots.Count).Count(s => rims.Meshes(s).Count > 0);
        int cars = 0;
        var configs = loader.AllPaths.Where(p => Regex.IsMatch(p, @"customdata/vp_[^/]+\.carcfg$", RegexOptions.IgnoreCase)).ToHashSet(StringComparer.OrdinalIgnoreCase);
        // Presets are "{car}_{n}.carcfg" / "{car}_dub.carcfg" next to the stock "{car}.carcfg".
        bool IsPreset(string p) => Regex.Match(p, @"^(.*)_(\d+|dub)\.carcfg$", RegexOptions.IgnoreCase) is { Success: true } m && configs.Contains(m.Groups[1].Value + ".carcfg");
        foreach (var path in configs.Where(p => !IsPreset(p)))
        {
            var cfg = CarConfig.Read(loader.ReadFile(path));
            for (int axle = 0; axle < 2; axle++)
            {
                Assert.InRange(cfg.TyreSlot(axle), 0, tyres.Slots.Count - 1);
                Assert.InRange(cfg.RimRadius(axle), 0.19f, 0.40f);   // rim_12..rim_28: 15-31 inches
            }
            Assert.InRange(cfg.RimModel, 0, rimModels - 1);
            cars++;
        }
        Assert.True(cars > 50, $"only {cars} stock configs");
    }
}

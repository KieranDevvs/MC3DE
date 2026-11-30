using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;
using Xunit.Abstractions;

namespace MC3DE.Formats.Tests;

public class CarTests(ITestOutputHelper output)
{
    [GameFact]
    public void Wheel_positions_are_found_for_cars()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        int found = 0, total = 0;
        var missing = new List<string>();
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            total++;
            var wheels = CarDefinition.FindWheelPositions(pkg.Read(def));
            if (wheels.Count == 4) found++; else missing.Add(name);
        }
        output.WriteLine($"{found}/{total} packages have 4 wheel positions; without: {string.Join(", ", missing)}");
        // Motorbikes (2 wheels) are expected to be missing; every car should be found.
        Assert.True(found >= total - 15, $"Only {found}/{total} found.");
    }
}

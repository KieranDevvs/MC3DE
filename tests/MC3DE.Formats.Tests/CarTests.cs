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

    /// <summary>
    /// The mesh shader table holds u16 indices from +0 (mesh-pck.md): every LOD-0 material of every car points inside
    /// the car's shader table, and each car's flat ground quad (`neonglow.mesh`) uses its `drop_shadow` shader.
    /// </summary>
    [GameFact]
    public void Car_mesh_materials_index_the_shader_table()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        int cars = 0, quads = 0;
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            if (CarDefinition.ReadShaderTableFull(data) is not { } table || CarDefinition.FindLodDescriptors(data) is not { } lods) continue;
            cars++;
            var names = CarDefinition.MeshNames(data);
            foreach (int h in PckMesh.FindEmbedded(data).Where(h => h < lods[1]))
            {
                var mesh = PckMesh.ReadAt(data, h);
                foreach (var m in mesh.Materials)
                    Assert.True(m.ShaderIndex < table.Count, $"{name} 0x{h:x}: shader {m.ShaderIndex} of {table.Count}");
                if (names.TryGetValue(h, out var n) && n == "neonglow.mesh")
                {
                    quads++;
                    Assert.Equal("drop_shadow", table[Assert.Single(mesh.Materials).ShaderIndex].Template);
                }
            }
        }
        output.WriteLine($"{cars} cars, {quads} drop-shadow quads");
        Assert.Equal((67, 57), (cars, quads));
    }
}

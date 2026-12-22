using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;
using Xunit.Abstractions;

namespace MC3DE.Formats.Tests;

public class CarTests(ITestOutputHelper output)
{
    /// <summary>C-05: exhaust.ppf's 64 tips, in `customexhausts` order, use only these three materials.</summary>
    [GameFact]
    public void Exhaust_tips_export_with_their_materials()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var model = new ModelLoader(assets).LoadCar("vp_350z_04.dat", tipsOnly: true);
        Assert.Equal(Enumerable.Range(0, 64).Select(i => $"exhaust.ppf#{i}"), model.Parts.Select(p => p.MeshPath));
        Assert.Equal(["colour:exhaust_tip_aa_chrome#__envmap__", "colour:exhaust_tip_black_matte", "colour:exhaust_tip_chrome#__envmap__", "colour:exhaust_tip_chrome#__specular__"],
            model.Parts.SelectMany(p => p.MaterialTextures).Distinct().Order(StringComparer.Ordinal));
    }

    /// <summary>F-19: the novelty heads (shared_tex.ppf slots 17..20) with their templates; the snowman's program-15
    /// key morphs (its melt), the pumpkin's shiny pass lays `fx_rider_vinyl_dot` and its glow is `chrome`'s own colour.</summary>
    [GameFact]
    public void Novelty_heads_export_with_their_materials()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var model = new ModelLoader(assets).LoadCar("vp_350z_04.dat", headsOnly: true);
        Assert.Equal(["head#0", "head#1", "head#2", "head#3"], model.Parts.Select(p => p.MeshPath));
        Assert.Equal([
            ["resources/vehicle/shared_tex.ppf#17@a50@default_shiny#__envmap__"],
            ["resources/vehicle/shared_tex.ppf#18@a50@default_shiny#fx_rider_vinyl_dot", "colour:head_chrome~204,204,63"],
            ["resources/vehicle/shared_tex.ppf#19@c50@lit_textured"],
            ["resources/vehicle/shared_tex.ppf#20@a50@lit_textured"]], model.Parts.Select(p => p.MaterialTextures.ToArray()));
        Assert.Equal("texture/fx_rider_vinyl_dot.tex", model.ShinyTexture["resources/vehicle/shared_tex.ppf#18@a50@default_shiny#fx_rider_vinyl_dot"]);
        Assert.Contains("resources/vehicle/shared_tex.ppf#20@a50@lit_textured", model.Morph);
        Assert.Equal(new System.Numerics.Vector4(0.8f, 0.5f, 0.5f, 1f), model.Texgen["colour:head_chrome~204,204,63"]);
    }

    [GameFact]
    public void Wheel_positions_are_found_for_cars()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        int found = 0, bikes = 0, total = 0;
        var missing = new List<string>();
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            total++;
            var wheels = CarDefinition.FindWheelPositions(pkg.Read(def));
            if (wheels.Count == 4) found++;
            else if (wheels.Count == 2 && CarDefinition.FindBikeWheels(pkg.Read(def)).Count == 2) bikes++;
            else missing.Add(name);
        }
        output.WriteLine($"{found} cars and {bikes} two-wheelers of {total}; without: {string.Join(", ", missing)}");
        // Every package is a car with four wheels or one of the 15 two-wheelers, whose wheels come from the model
        // object's +0x3824 / +0x3828 records (FUN_002DC5B8) whatever the records are named.
        Assert.Empty(missing);
        Assert.Equal(15, bikes);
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
        // Every car since the shader table's tag is matched with the pack's tag set (the vp_d_* cars, SL500/SL55); 4
        // more quads named since MeshNames reads past the LOD lists' null package-part entries (2026-12-14).
        Assert.Equal((94, 87), (cars, quads));
    }

    /// <summary>
    /// GU-12: every car with a `car_window` holds its class defaults for `tintR..A` (0.25, 0.285, 0.25, 0.5), and
    /// the shader instances' state lists parse: the 350Z's `black_matte` sets `basecolor` (state 8) to 0, its
    /// `carbon_fiber` to 0x80FFFFFF (`basecolor 255 255 255 255`, alpha halved).
    /// </summary>
    [GameFact]
    public void Window_tint_and_instance_states()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        int cars = 0;
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            // Only packs with a car_window instance register its parameters (the bikes have none).
            if (!CarDefinition.ReadShaderTableFull(data)!.Any(t => t.Template == "car_window")) { Assert.Null(CarDefinition.ReadRegistryValue(data, "tintG")); continue; }
            Assert.True(CarDefinition.ReadRegistryValue(data, "tintG") == 0.285f, $"{name}: tintG {CarDefinition.ReadRegistryValue(data, "tintG")}");
            Assert.Equal((63, 72, 63, 127), CarDefinition.ReadWindowTint(data));
            cars++;
        }
        Assert.InRange(cars, 60, 94);
        var p350 = loader.Package("vp_350z_04.dat");
        var states = CarDefinition.ReadShaderStates(p350.Read(p350.Entries.First(e => e.Name.EndsWith("/vp_350z_04.pck"))));
        Assert.Equal(0u, states[1][8]);
        Assert.Equal(0x80FFFFFFu, states[11][8]);
    }

    /// <summary>
    /// R-08: each shader's draw bucket (instance +4 bits 7..11), the model draw sweep that draws it (FUN_002A98C8):
    /// the body sweeps 0..4 in pass 0x100 (FUN_00304278), the glass sweeps 5 / 6 in pass 0x400 (FUN_003033E8).
    /// </summary>
    [GameFact]
    public void Shader_buckets_place_the_window_in_the_glass_sweep()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var pkg = loader.Package("vp_350z_04.dat");
        var data = pkg.Read(pkg.Entries.First(e => e.Name.EndsWith("/vp_350z_04.pck")));
        var templates = CarDefinition.ReadShaderTable(data)!;
        var buckets = CarDefinition.ReadShaderBuckets(data);
        var expected = new Dictionary<string, int>
        {
            ["carpaint"] = 0, ["chrome"] = 0, ["lit_textured"] = 1, ["licenseplate"] = 1, ["rubber"] = 2, ["aa_trim"] = 3,
            ["colored_glass"] = 4, ["car_window"] = 5,
        };
        int seen = 0;
        // The table entries that are shader instances themselves (a template at +0x28).
        foreach (int i in CarDefinition.ReadShaderStates(data).Keys)
            if (i < templates.Count && expected.TryGetValue(templates[i], out int b))
            {
                Assert.True(b == buckets[i], $"{i} {templates[i]}: bucket {buckets[i]}");
                seen++;
            }
        // Entry 4 is a class-5 switch (+0x30 → car_decal / car_decal_chrome, both bucket 4) whose own bucket is 6: the
        // table entry gates the draw, so the decal draws in the last sweep, after the window.
        Assert.Equal(("car_decal", 6), (templates[4], buckets[4]));
        Assert.True(seen >= 9, $"{seen} instances checked");
    }

    /// <summary>
    /// GU-12: `colored_glass` instances (shader class 0x0E) carry their own colour at +0x50..+0x5C, written as
    /// `basecolor` by the class's draw setup FUN_003B73B8: the 350Z's taillight lens is translucent red, its other
    /// glass dark.
    /// </summary>
    [GameFact]
    public void Colored_glass_instances_carry_their_colour()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var pkg = loader.Package("vp_350z_04.dat");
        var data = pkg.Read(pkg.Entries.First(e => e.Name.EndsWith("/vp_350z_04.pck")));
        var glass = CarDefinition.ReadGlassColours(data);
        Assert.Equal([6, 23, 37], glass.Keys.Order());
        Assert.Equal((127, 5, 5, 125, 0), glass[37]);
        Assert.Equal((5, 5, 5, 100, 0), glass[23]);
    }

    /// <summary>R-11: the chrome classes' texgen and colour (CarDefinition.ChromeSetup): mem 53.x 0.8 (`chrome`,
    /// `exhaust_chrome`, `masked_chrome`) or 0.2 (`aa_chrome`), texture matrix 0.5 / 0.5, the registry's or the
    /// instance's own colour and ambient lift; `chrome headlight` has lift `headlights_on` (0 in every pack).</summary>
    [GameFact]
    public void Chrome_slots_carry_their_texgen()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var seen = new SortedSet<string>();
        string[] slots = [.. "rgba".Select(x => $"chrome_color_{x}"), .. "rgba".Select(x => $"side_exhaust_chrome_color_{x}")];
        int slotted = 0;
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            // The slots the car's colours are written to each frame.
            if (CarDefinition.ReadChromeSlots(data) is { } found)
                for (int i = 0; i < 8; i++)
                    if (found[i] is { } slot) { Assert.Equal(slots[i], slot); slotted++; }
            var bindings = CarDefinition.ReadShaderBindings(data) ?? [];
            for (int i = 0; i < bindings.Count; i++)
            {
                if (bindings[i].Template is not ("chrome" or "aa_chrome" or "exhaust_chrome" or "masked_chrome")) continue;
                // Only a key without a `~` suffix takes the car's colour, so no own colour may equal the registry's.
                if (CarDefinition.ChromeHasOwnColour(data, bindings[i].Template, i))
                    Assert.NotEqual(CarDefinition.ChromeSetup(data, bindings[i].Template, -1), CarDefinition.ChromeSetup(data, bindings[i].Template, i));
                var (tg, c) = CarDefinition.ChromeSetup(data, bindings[i].Template, i)!.Value;
                Assert.Equal(bindings[i].Template == "aa_chrome" ? 0.2f : 0.8f, tg.X);
                Assert.Equal((0.5f, 0.5f), (tg.Y, tg.Z));
                seen.Add($"{bindings[i].Template} {string.Join('+', bindings[i].Bindings)} ({c.R},{c.G},{c.B}) lift {tg.W}");
            }
        }
        foreach (var s in seen) output.WriteLine(s);
        output.WriteLine($"{slotted} colour slots");
        Assert.True(slotted > 400, $"{slotted} colour slots");
        Assert.Contains("chrome __envmap__ (255,255,255) lift 1", seen);
        var model = loader.LoadCar("vp_350z_04.dat");
        Assert.Equal(new System.Numerics.Vector4(0.8f, 0.5f, 0.5f, 1f), model.Texgen["colour:chrome#__envmap__"]);
        Assert.Equal(new System.Numerics.Vector4(0.8f, 0.5f, 0.5f, 0.2f), model.Texgen["colour:chrome#__envmap__~255,255,255,0.2"]);
        Assert.Equal(new System.Numerics.Vector4(0.8f, 0.5f, 0.5f, 0f), model.Texgen["colour:chrome#__envmap__~255,255,255,0~headlight"]);
        Assert.Equal("chromeHeadlight", model.Lights["colour:chrome#__envmap__~255,255,255,0~headlight"]);
        Assert.Equal(new System.Numerics.Vector4(0.2f, 0.5f, 0.5f, 1f), model.Texgen["colour:aa_chrome#__envmap__"]);
        Assert.Equal(new System.Numerics.Vector4(0.8f, 0.5f, 0.5f, 1f), model.Texgen["colour:chrome#__specular__"]);
    }

    /// <summary>R-11: `car_window` binds (`none`, `__envmap__`) in every pack, and every pack holds the class's
    /// `WinFresnel*` defaults (0.2, 0.2, 0.9, 0.99); the 350Z's window key carries them for program 10's second pass.</summary>
    [GameFact]
    public void Window_keys_carry_the_fresnel_pass()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        int windows = 0;
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            foreach (var (template, names) in CarDefinition.ReadShaderBindings(data) ?? [])
            {
                if (template != "car_window") continue;
                Assert.Equal(["none", "__envmap__"], names);
                Assert.Equal(new System.Numerics.Vector4(0.2f, 0.2f, 0.9f, 0.99f), CarDefinition.ReadWindowFresnel(data));
                windows++;
            }
        }
        Assert.Equal(86, windows);
        var model = loader.LoadCar("vp_350z_04.dat");
        Assert.Equal(new System.Numerics.Vector4(0.2f, 0.2f, 0.9f, 0.99f), model.WindowFresnel["none@car_window"]);
    }

    /// <summary>R-11: every `carbon_fiber` instance binds (`fx_carbon_fiber`, `__specular__`, `__envmap__`) and scales
    /// its UVs by 1 or 20 (mem 52 = (s, s / 2 when s &gt; 1.1)); the keys carry it.</summary>
    [GameFact]
    public void Carbon_keys_carry_the_uv_scale()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var scales = new SortedSet<string>();
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            var bindings = CarDefinition.ReadShaderBindings(data) ?? [];
            for (int i = 0; i < bindings.Count; i++)
            {
                if (bindings[i].Template != "carbon_fiber") continue;
                Assert.Equal(["fx_carbon_fiber", "__specular__", "__envmap__"], bindings[i].Bindings.Take(3));
                scales.Add(CarDefinition.CarbonUvScale(data, i)!.Value.ToString());
            }
        }
        Assert.Equal(["<1, 0>", "<20, 10>"], scales);
        var model = loader.LoadCar("vp_350z_04.dat");
        Assert.Contains(model.Carbon, kv => kv.Key.EndsWith("fx_carbon_fiber.tex@carbon_fiber") && kv.Value == new System.Numerics.Vector2(1, 0));
    }

    /// <summary>R-11: every `masked_chrome` instance's second pass layer binds `__envmap__` (its template's `texture
    /// %1`), whatever its first layer lists; the keys carry the class setup's texgen and pass 2's states.</summary>
    [GameFact]
    public void Masked_chrome_keys_carry_the_envmap_pass()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var instanceSet = new HashSet<(string, int)>();
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            var bindings = CarDefinition.ReadShaderBindings(data) ?? [];
            for (int i = 0; i < bindings.Count; i++)
            {
                if (bindings[i].Template != "masked_chrome") continue;
                Assert.Equal(["__envmap__"], CarDefinition.SecondLayerTextures(data, i));
                instanceSet.Add((name, CarDefinition.ShaderInstance(data, CarDefinition.ShaderTableObjects(data)!.Value.Objects[i]!.Value)!.Value));
            }
        }
        Assert.Equal(172, instanceSet.Count);
        var model = loader.LoadCar("vp_350z_04.dat");
        var keys = model.MaskedChrome.Keys.Where(k => !model.RimOverlay.Contains(k) && !model.Brakes.ContainsKey(k)).Order().ToList();
        Assert.Equal(["colour:masked_chrome#__logo__", "resources/vehicle/vp_350z_04/vp_350z_04.pck#vp_350z_04_trim@masked_chrome"], keys);
        Assert.All(keys, k => Assert.Equal(new System.Numerics.Vector4(0.8f, 0.5f, 0.5f, 1f), model.MaskedChrome[k]));
        Assert.All(keys, k => Assert.Equal([(3, 0), (4, 1), (9, 15)], model.MaterialStates[k].OrderBy(e => e.Key).Select(e => (e.Key, e.Value))));
    }

    /// <summary>R-13: the rim pack's slots carry their own shader tables (tag delta +0x1308, read on the rebased slot):
    /// every `more_chrome_wheel_hi_lod` / `_aa` instance binds the environment map or its specular copy as %0 (VU program
    /// 17's one pass) and every `more_chrome_wheel` instance's second layer binds one of the two. The 350Z's stock rim
    /// keys carry program 17's texgen with the class default lift, rig-lit under `modulate2x`.</summary>
    [GameFact]
    public void Rim_chrome_keys_carry_program_17s_texgen()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var pack = loader.Ppf("resources/vehicle/rim.ppf");
        int hiLod = 0;
        var masked = new Dictionary<string, int>();
        for (int slot = 0; slot < pack.Slots.Count; slot++)
        {
            if (ModelLoader.RebasedSlot(pack, slot) is not { } data || CarDefinition.ReadShaderBindings(data) is not { } binds) continue;
            for (int i = 0; i < binds.Count; i++)
            {
                if (binds[i].Template is "more_chrome_wheel_hi_lod" or "more_chrome_wheel_hi_lod_aa")
                {
                    Assert.Contains(binds[i].Bindings[0], new[] { "__envmap__", "__specular__" });
                    hiLod++;
                }
                if (binds[i].Template == "more_chrome_wheel")
                {
                    string second = CarDefinition.SecondLayerTextures(data, i)?.FirstOrDefault() ?? "none";
                    masked[second] = masked.GetValueOrDefault(second) + 1;
                }
            }
        }
        output.WriteLine($"{hiLod} hi-lod chrome instances; more_chrome_wheel: {string.Join(", ", masked.Select(kv => $"{kv.Key} {kv.Value}"))}");
        Assert.Equal(403, hiLod);
        Assert.Equal(["__envmap__", "__specular__"], masked.Keys.Order());
        var model = loader.LoadCar("vp_350z_04.dat");
        const string key = "colour:more_chrome_wheel_hi_lod#__specular__";
        Assert.Contains(key, model.RimChrome);
        // GU-169: the brake's two shaders, the disc over `__specular__`; the bikes' glowing ring and its cold carrier.
        Assert.Equal(["caliper", "rotor"], model.Brakes.Values.Order());
        Assert.Contains(model.Brakes.Single(b => b.Value == "rotor").Key, model.MaskedSpecular);
        var bike = new ModelLoader(assets) { BakeCityLayers = false }.LoadCar("vp_ducati_999r_04.dat");
        Assert.Equal(3, bike.Brakes.Count(b => b.Value == "bikeRotor"));
        var carriers = bike.MaskedChrome.Where(m => m.Key.EndsWith("@bike_brake_rotor_no_glow")).ToList();
        Assert.Equal(3, carriers.Count);
        Assert.All(carriers, m => Assert.Equal(0.25f, m.Value.W));
        Assert.All(carriers, m => Assert.Equal(63 / 128f, bike.RigLit[m.Key].X));
        // `wheel_inner` binds no texture: black by its own basecolor.
        Assert.Contains("none@wheel_inner~0,0,0,256", model.VertexColour);
        Assert.Equal(new System.Numerics.Vector4(0.8f, 0.5f, 0.5f, 0.2f), model.Texgen[key]);
        Assert.Equal(new System.Numerics.Vector4(255 / 128f, 255 / 128f, 255 / 128f, 1f), model.RigLit[key]);
        Assert.Contains(key, model.Opaque);
    }

    /// <summary>
    /// R-13: the rims' `tex_overlay_chrome_wheel_hi_lod` (pass 1 the hi-lod chrome of its first layer's map, pass 2 a
    /// fresh pass: program 1's unlit branch with its second layer's texture × the inherited rim colour) and
    /// `default_shiny_rim(_no_alpha)` (program 11: the rig-lit texture, then the second layer's map through the texgen)
    /// are keyed on the rim's own texture. Every vertex of the overlay's mesh has +128 = (255, 255, 255, 255), so pass 2's
    /// byte factor is 1. The 350Z's stock rim carries both.
    /// </summary>
    [GameFact]
    public void Overlay_and_shiny_rims_are_keyed_on_their_texture()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var pack = loader.Ppf("resources/vehicle/rim.ppf");
        int overlay = 0, shiny = 0, vertices = 0;
        for (int slot = 0; slot < pack.Slots.Count; slot++)
        {
            if (ModelLoader.RebasedSlot(pack, slot) is not { } data || CarDefinition.ReadShaderBindings(data) is not { } binds) continue;
            for (int i = 0; i < binds.Count; i++)
            {
                string? second = CarDefinition.SecondLayerTextures(data, i)?.FirstOrDefault();
                if (binds[i].Template == "tex_overlay_chrome_wheel_hi_lod")
                {
                    Assert.Contains(binds[i].Bindings[0], new[] { "__envmap__", "__specular__" });
                    Assert.False(second is null or "__envmap__" or "__specular__");
                    overlay++;
                }
                if (binds[i].Template is "default_shiny_rim" or "default_shiny_rim_no_alpha")
                {
                    Assert.Contains(second, new[] { "__envmap__", "__specular__" });
                    shiny++;
                }
            }
            foreach (var part in loader.LoadSlot("resources/vehicle/rim.ppf", slot).Parts)
                foreach (var mat in part.Mesh.Materials)
                {
                    if (mat.ShaderIndex >= binds.Count || binds[mat.ShaderIndex].Template != "tex_overlay_chrome_wheel_hi_lod") continue;
                    foreach (int v in mat.Triangles.Distinct())
                    {
                        Assert.Equal(new System.Numerics.Vector4(255, 255, 255, 255), part.Mesh.Vertices[v].Dent);
                        vertices++;
                    }
                }
        }
        output.WriteLine($"{overlay} overlay instances ({vertices} vertices), {shiny} shiny");
        Assert.True(overlay > 0 && shiny > 0 && vertices > 0);
        var model = loader.LoadCar("vp_350z_04.dat");
        // The 350Z's overlay instance passes its own colour arguments (GU-127), the class default, so the car's
        // `RimChromecolor` does not reach it.
        string o = model.RimOverlay.Single(k => k.Contains("@tex_overlay#__specular__", StringComparison.Ordinal));
        Assert.DoesNotContain(o, model.RimChrome);
        Assert.Equal(new System.Numerics.Vector4(1, 1, 1, 0.2f), model.RimOwnColour[o]);
        Assert.Contains(o, model.MaskedSpecular);
        Assert.Equal(new System.Numerics.Vector4(0.8f, 0.5f, 0.5f, 0.2f), model.MaskedChrome[o]);
        Assert.Equal(new System.Numerics.Vector4(255 / 128f, 255 / 128f, 255 / 128f, 1f), model.RigLit[o]);
        string sh = model.ShinyRim.Keys.Single(k => k.Contains("@default_shiny_rim", StringComparison.Ordinal));
        Assert.EndsWith("@default_shiny_rim#__envmap__", sh);
        Assert.Equal((false, false), model.ShinyRim[sh]);
        Assert.Equal(new System.Numerics.Vector4(255 / 128f, 255 / 128f, 255 / 128f, 1f), model.RigLit[sh]);
        Assert.DoesNotContain(sh, model.RimChrome);
        Assert.DoesNotContain(sh, model.Texgen.Keys);
        // GU-172: the body's `default_shiny` (the same class) adds the map the same way; `rubber` lays `__specular__`.
        Assert.Contains(model.ShinyRim, kv => kv.Key.EndsWith("@default_shiny", StringComparison.Ordinal) && kv.Value == (false, false));
        // GU-127: though two-pass, both carry their first pass's own list (blendset normal, alphafunc greaterequal,
        // alpharef 32, colorwrite rgba, failalpha rgbaonly: the x_off save's TEST 0x5110B / ALPHA 0x44), so the engine
        // draws them on the GEQUAL pipelines' premultiplied fold.
        (int, int)[] shinyStates = [(3, 0), (4, 5), (5, 32), (9, 15), (12, 1)];
        Assert.Equal(shinyStates, model.MaterialStates[sh].OrderBy(e => e.Key).Select(e => (e.Key, e.Value)));
        string body = model.ShinyRim.Keys.First(k => k.EndsWith("@default_shiny", StringComparison.Ordinal));
        Assert.Equal(shinyStates, model.MaterialStates[body].OrderBy(e => e.Key).Select(e => (e.Key, e.Value)));
        Assert.Contains(model.Rubber, kv => kv.Key.EndsWith("@rubber", StringComparison.Ordinal) && kv.Value);
    }

    /// <summary>
    /// R-13: `sprocket` (the bikes; class vtable 0x62ED38, draw FUN_003BA780) is masked chrome: pass 1 writes texture
    /// %0's alpha × the vertex alpha byte / 255 (every sprocket vertex holds 255), pass 2 lays `__envmap__` (every
    /// instance's second layer) × the rig lifted by 0.2 × 255 / 128 by it, at 0.5 · (0.8 · clip.xy + n_c.xy) + 0.5.
    /// </summary>
    [GameFact]
    public void Sprocket_is_rig_lit_masked_chrome()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var model = loader.LoadCar("vp_ducati_999r_04.dat");
        string key = model.MaskedLit.Single(k => !k.Contains("brake.ppf"));
        Assert.EndsWith("@sprocket", key);
        Assert.Equal(new System.Numerics.Vector4(0.8f, 0.5f, 0.5f, 0.2f), model.MaskedChrome[key]);
        Assert.Equal(new System.Numerics.Vector4(255 / 128f, 255 / 128f, 255 / 128f, 1f), model.RigLit[key]);
        Assert.DoesNotContain(key, model.MaskedSpecular);
        Assert.DoesNotContain(key, model.RimChrome);
        Assert.Equal([(3, 0), (4, 1), (9, 15)], model.MaterialStates[key].OrderBy(e => e.Key).Select(e => (e.Key, e.Value)));
        int vertices = 0;
        foreach (var part in model.Parts)
            for (int k = 0; k < part.Mesh.Materials.Count; k++)
            {
                if (part.MaterialTextures[k] != key) continue;
                foreach (int v in part.Mesh.Materials[k].Triangles.Distinct())
                {
                    Assert.Equal(255f, part.Mesh.Vertices[v].Dent.W);
                    vertices++;
                }
            }
        Assert.True(vertices > 0);
    }

    /// <summary>
    /// GU-127: rim chrome instances that set their own colour (flag +0x40, or +0x60 on `more_chrome_wheel`), which the
    /// class draws FUN_003BDC50 / FUN_003BE4D0 use in place of the car's `RimChromecolor`: 2026-12-21's count in
    /// `rim.ppf` was 500 flagged instances, 74 of them not the class default (1, 1, 1, 0.2). Every flagged key is
    /// exported with its colour and is not one of the car-coloured keys.
    /// </summary>
    [GameFact]
    public void Rim_chrome_instances_with_their_own_colour_keep_it()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var pack = loader.Ppf("resources/vehicle/rim.ppf");
        int flagged = 0, coloured = 0, keys = 0;
        for (int slot = 0; slot < pack.Slots.Count; slot++)
        {
            if (ModelLoader.RebasedSlot(pack, slot) is not { } data || CarDefinition.ShaderTableObjects(data) is not { } table) continue;
            for (int i = 0; i < table.Objects.Count; i++)
                if (CarDefinition.RimOwnColour(data, i) is { } c)
                {
                    flagged++;
                    if (c != new System.Numerics.Vector4(1, 1, 1, 0.2f)) coloured++;
                    Assert.InRange(c.W, 0f, 1f);
                }
        }
        var rims = loader.LoadCar("vp_350z_04.dat", rimsOnly: true);
        foreach (var (key, _) in rims.RimOwnColour)
        {
            Assert.DoesNotContain(key, rims.RimChrome);
            Assert.Contains("~own(", key);
            keys++;
        }
        output.WriteLine($"{flagged} flagged rim instances, {coloured} not the default, {keys} exported keys");
        Assert.True(flagged > 400);
        Assert.True(coloured > 50);
        Assert.True(keys > 0);
    }

    /// <summary>
    /// R-13: the base renderer's lit templates (no registered `ps2microcode`, `lighting dir`, `texgen passthru`, `texsrc
    /// 0`) run VU program 1's lit branch, min(rig, 1) × vertex colour / 255 × mem 42 (vu1.md "Program 1"). On the rims
    /// (`wheel_inner`, `wheel_floating_poly`, `single_pass_wheel`) every vertex's +128 bytes are (255, 255, 255, 255),
    /// so the vertex colour factor is 1 and the alpha byte (not exported) leaves the alpha alone.
    /// </summary>
    [GameFact]
    public void Base_renderer_rim_templates_are_lit_by_program_1()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var pack = loader.Ppf("resources/vehicle/rim.ppf");
        int vertices = 0;
        for (int slot = 0; slot < pack.Slots.Count; slot++)
        {
            if (ModelLoader.RebasedSlot(pack, slot) is not { } data || CarDefinition.ReadShaderBindings(data) is not { } binds) continue;
            foreach (var part in loader.LoadSlot("resources/vehicle/rim.ppf", slot).Parts)
                foreach (var mat in part.Mesh.Materials)
                {
                    if (mat.ShaderIndex >= binds.Count || binds[mat.ShaderIndex].Template is not ("wheel_inner" or "wheel_floating_poly" or "single_pass_wheel")) continue;
                    foreach (int i in mat.Triangles.Distinct())
                    {
                        Assert.Equal(new System.Numerics.Vector4(255, 255, 255, 255), part.Mesh.Vertices[i].Dent);
                        vertices++;
                    }
                }
        }
        output.WriteLine($"{vertices} base-renderer rim vertices, all white");
        Assert.True(vertices > 3000);
        // The Bel Air's rim: wheel_floating_poly (basecolor 255 255 255 127, modulate2x), normal blend.
        var model = loader.LoadCar("vp_belair_57.dat");
        string key = model.VertexColour.Single(k => k.Contains("@wheel_floating_poly", StringComparison.Ordinal));
        Assert.Equal(new System.Numerics.Vector4(255 / 128f, 255 / 128f, 255 / 128f, 64 / 128f), model.RigLit[key]);
    }

    /// <summary>
    /// GU-131: the car and bike packs' drop shadow quad (the mesh with the `drop_shadow` shader: `neonglow.mesh`,
    /// `shadow.mesh` on the '68 Corvette) is exported apart from the body, never as a body part.
    /// </summary>
    [GameFact]
    public void Drop_shadow_quad_is_kept_apart_from_the_body()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        foreach (var (name, halfWidth) in new[] { ("vp_350z_04", 1.437f), ("vp_aprilia_mille_04", 0.407f), ("vp_corvette_68", 0f) })
        {
            var model = loader.LoadCar($"{name}.dat");
            var quad = model.DropShadow!;
            output.WriteLine($"{name}: {quad.Length / 15} triangles");
            Assert.True(quad.Length > 0 && quad.Length % 15 == 0);
            Assert.All(quad.Chunk(5), c => Assert.InRange(c[1], -0.1f, 0.1f));
            if (halfWidth > 0) Assert.Equal(halfWidth, quad.Chunk(5).Max(c => c[0]), 2);
            Assert.DoesNotContain(model.Parts, p => p.MeshPath.Contains("neonglow", StringComparison.Ordinal) || p.MeshPath.Contains("shadow", StringComparison.OrdinalIgnoreCase));
        }
    }

    /// <summary>
    /// GU-12: `aa_trim` and `carpaint_novinyl` bind only the paint map (`__metalflake__`) and draw it through VU program
    /// 6's texgen (CarDefinition.MetalflakeTexgen). Every pack keeps the class defaults: `trim_color` (1, 1, 1, 1) and
    /// `CarPaintEnvScale` 0; the export tags the slot key with the texgen and aa_trim's basecolor is the trim tint.
    /// </summary>
    [GameFact]
    public void Metalflake_slots_carry_their_texgen()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        int trims = 0, novinyl = 0;
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            foreach (var b in CarDefinition.ReadShaderBindings(data) ?? [])
            {
                if (b.Template is not ("aa_trim" or "carpaint_novinyl")) continue;
                Assert.Equal(["__metalflake__"], b.Bindings);
                var tg = CarDefinition.MetalflakeTexgen(data, b.Template)!.Value;
                if (b.Template == "aa_trim") { trims++; Assert.Equal(new System.Numerics.Vector4(0.439f, 1f, 0.5f, 1f), tg); Assert.Equal((255, 255, 255, 255), CarDefinition.ReadTrimTint(data)); }
                else { novinyl++; Assert.Equal(new System.Numerics.Vector4(0f, 0.5f, 0.5f, 0f), tg); }
            }
        }
        output.WriteLine($"aa_trim instances {trims}, carpaint_novinyl {novinyl}");
        Assert.True(trims > 0 && novinyl > 0);
        var model = loader.LoadCar("vp_350z_04.dat");
        Assert.Equal(new System.Numerics.Vector4(0.439f, 1f, 0.5f, 1f), model.Texgen["colour:aa_trim#__metalflake__"]);
    }

    /// <summary>
    /// GU-12: each car pack holds its own `vp_&lt;car&gt;_trim` texture (PSMT8, resident: the level slot's handle has
    /// no pack bits) plus `window` and `noalpha`, and every texture a shader binds is either one of these or a shared
    /// car texture on the disc.
    /// </summary>
    [GameFact]
    public void Car_packs_hold_their_trim_texture()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        int cars = 0;
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            var own = CarDefinition.ReadPackTextures(data);
            // Usually `<car>_trim`; a few differ (`vp_corvettez06_03`, `vp_hummer_trim`, the G55's `vp_g500_03_trim`).
            var trim = Assert.Single(own, t => t.Key is not ("window" or "noalpha")).Value;
            Assert.Equal(MC3DE.Formats.Ps2.Psm.T8, trim.Tex0.Psm);
            Assert.Equal(trim.Tex0.Width * trim.Tex0.Height * 4, MC3DE.Formats.Textures.CityTextures.DecodeRgba(data, trim).Length);
            foreach (var (_, tex) in CarDefinition.ReadShaderTableFull(data)!)
                if (tex is not null and not "none" && !own.ContainsKey(tex))
                    Assert.True(assets.Entries.Any(e => e.Name.EndsWith($"vehicle/shared_texture/texture/{tex}.tex", StringComparison.OrdinalIgnoreCase)), $"{name}: {tex}");
            // Some shaders point at the pack's texture object itself rather than a by-name binding: the H2's rubber
            // at `vp_h2_03_trim`, the glass at `window`.
            if (name == "vp_h2_03")
            {
                var bindings = CarDefinition.ReadShaderBindings(data)!;
                Assert.Contains(bindings, b => b.Template == "rubber" && b.Bindings.SequenceEqual(["vp_h2_03_trim"]));
                Assert.Contains(bindings, b => b.Template == "colored_glass" && b.Bindings.SequenceEqual(["window"]));
            }
            cars++;
        }
        Assert.Equal(94, cars);
    }

    /// <summary>
    /// The skeleton (CarDefinition.ReadSkeleton) reads for every car, parents precede children, and each bone's stored
    /// +0x00 position is the sum of the offsets down its chain (the Euler rotations are not applied to it: with them,
    /// either convention misses the Corvette's rotated pop-up headlight bones by ~3 cm).
    /// </summary>
    [GameFact]
    public void Car_skeletons_compose_to_their_model_positions()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        int cars = 0, bones = 0;
        float worst = 0;
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            if (CarDefinition.FindLodDescriptors(data) is null) continue;
            var skel = CarDefinition.ReadSkeleton(data);
            Assert.True(skel is not null, name);
            cars++;
            var world = new System.Numerics.Matrix4x4[skel!.Count];
            for (int i = 0; i < skel.Count; i++)
            {
                var b = skel[i];
                var local = System.Numerics.Matrix4x4.CreateTranslation(b.Offset);
                Assert.True(b.Parent < i, $"{name} bone {i}: parent {b.Parent}");
                world[i] = b.Parent < 0 ? local : local * world[b.Parent];
                float err = (world[i].Translation - b.ModelPosition).Length();
                worst = Math.Max(worst, err);
                Assert.True(err < 1e-3f, $"{name} {b.Name}: {world[i].Translation} vs {b.ModelPosition}");
                bones++;
            }
            Assert.Equal(-1, skel[0].Parent);
            // Every LOD mesh's bone (the descriptor's third array) is a bone of this skeleton.
            foreach (var (header, bone) in CarDefinition.MeshBones(data))
                Assert.True(bone >= 0 && bone < skel.Count, $"{name} mesh 0x{header:x}: bone {bone} of {skel.Count}");
        }
        output.WriteLine($"{cars} cars, {bones} bones, worst {worst}");
        Assert.True(cars >= 67, $"{cars} cars");
    }

    /// <summary>The per-car LOD distances (vehicle model +0x3878) read for every car and increase.</summary>
    [GameFact]
    public void Car_lod_distances_are_read()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var seen = new SortedDictionary<string, int>();
        int cars = 0;
        foreach (var pkgPath in loader.PackagePaths)
        {
            var pkg = loader.Package(pkgPath);
            string name = Path.GetFileNameWithoutExtension(pkgPath);
            var def = pkg.Entries.FirstOrDefault(e => e.Name.EndsWith($"/{name}.pck"));
            if (def is null) continue;
            var data = pkg.Read(def);
            if (CarDefinition.FindLodDescriptors(data) is null) continue;
            var d = CarDefinition.ReadLodDistances(data);
            Assert.True(d is not null, name);
            Assert.True(d![0] <= d[1] && d[1] <= d[2], $"{name}: {string.Join(", ", d)}");
            string key = string.Join("/", d);
            seen[key] = seen.GetValueOrDefault(key) + 1;
            cars++;
        }
        output.WriteLine($"{cars} cars: " + string.Join("; ", seen.Select(kv => $"{kv.Key} ×{kv.Value}")));
        Assert.Equal(94, cars);
        Assert.Equal("30/50/100/110", Assert.Single(seen).Key);
    }

    /// <summary>
    /// The bone writers' tables (CarDefinition.ReadBoneRig, R-19): the 350Z's trunk and first exhaust pair with its
    /// bone data corners, the Diablo's pop-up angle M+0x3640, the Cien's five aero parts and the SLR's half-raise flag.
    /// </summary>
    [GameFact]
    public void Bone_rig_reads_the_model_tables()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var z = loader.LoadCar("vp_350z_04.dat");
        var rig = Assert.IsType<CarBoneRig>(z.BoneRig);
        Assert.Equal(16, rig.Trunk);
        Assert.False(rig.HalfRaise);
        Assert.All(rig.Popups, b => Assert.Equal(-1, b));
        Assert.Empty(rig.Aero);
        var tip = rig.Tips.Single(t => t.Bumper == 0 && t.Outlet == 0);
        Assert.Equal(114, tip.Bone);
        Assert.Equal(-0.400264f, tip.Position[0], 5);
        Assert.Equal(2.071635f, tip.Lo[2], 5);
        Assert.Equal(-0.380573f, tip.Hi[0], 5);
        Assert.Equal(114, z.ExhaustBones!["b0_exhaust0"]);
        // The skeleton's rest locals rebuild the exported part placement (hood bone 41 under `hood`).
        var sk = z.Skeleton!;
        System.Numerics.Matrix4x4 World(int b) => sk[b].Parent < 0 ? sk[b].Local : sk[b].Local * World(sk[b].Parent);
        Assert.Equal(new System.Numerics.Vector3(0, 1.240f, 0.767f), World(16).Translation, new Vec3Near(1e-3f));
        // The package's hoods are modelled in their bone's space and placed on its rest (the stock one on bone 41).
        var hood = z.Parts.First(p => p.MeshPath.Contains("hd_stk_350z") && p.Bone is not null);
        Assert.Equal(41, hood.Bone);
        Assert.Equal(World(41).Translation, hood.Transform.Translation, new Vec3Near(1e-4f));
        Assert.Equal(new System.Numerics.Vector3(0, 0.913f, -0.695f), hood.Transform.Translation, new Vec3Near(1e-3f));

        var diablo = loader.LoadCar("vp_d_diablo_98.dat").BoneRig!;
        Assert.Equal(0.698f, diablo.PopupAngle, 3);
        Assert.Contains(diablo.Popups, b => b >= 0);
        var cien = loader.LoadCar("vp_cien_02.dat").BoneRig!;
        Assert.Equal(5, cien.Aero.Count);
        Assert.Equal(-0.056549f, cien.Aero[0].Turn[0], 5);
        Assert.Equal(0.876f, cien.Aero[0].Position[1], 3);
        var slr = loader.LoadCar("vp_slr_mclaren_04.dat").BoneRig!;
        Assert.True(slr.HalfRaise);
        Assert.Single(slr.Aero);
    }

    /// <summary>
    /// The rim models' level-0 sub-meshes and their matrix bytes (header +6, read by the lodgroup draw FUN_002A7EF8):
    /// eight rims carry a spinner insert on matrix 1.
    /// </summary>
    [GameFact]
    public void Rim_spinners_are_the_matrix_one_sub_meshes()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var pack = loader.Ppf("resources/vehicle/rim.ppf");
        var spinners = Enumerable.Range(0, pack.Slots.Count).Where(s => ModelLoader.SlotLevel(pack, s, 0)?.Any(m => m.Matrix == 1) == true).ToList();
        output.WriteLine("spinner rims: " + string.Join(", ", spinners));
        Assert.Equal(new[] { 25, 26, 27, 28, 30, 31, 33, 37 }, spinners);
        var level0 = ModelLoader.SlotLevel(pack, 28, 0)!;
        Assert.Equal(2, level0.Count);
        Assert.All(level0, m => Assert.Contains(pack.Meshes(28), x => x.Header == m.Header));
    }

    /// <summary>
    /// Every car pack stores the two bones its damaged engine smokes from (model object +0x3154 / +0x3158,
    /// FUN_002EFD98), and only 42 of the 94 name them `engine_smk_<k>`.
    /// </summary>
    [GameFact]
    public void Every_car_has_two_engine_smoke_bones()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        int cars = 0, named = 0;
        foreach (var e in assets.Entries.Where(e => Path.GetFileName(e.Name).StartsWith("vp_") && e.Name.EndsWith(".dat")).DistinctBy(e => e.Name))
        {
            var pack = loader.Package(e.Name);
            string name = Path.GetFileNameWithoutExtension(e.Name) + ".pck";
            if (pack.Entries.FirstOrDefault(p => Path.GetFileName(p.Name).Equals(name, StringComparison.OrdinalIgnoreCase)) is not { } main) continue;
            var data = pack.Read(main);
            var bones = CarDefinition.ReadEngineSmokeBones(data);
            Assert.Equal(2, bones.Length);
            int count = CarDefinition.ReadSkeleton(data)!.Count;
            Assert.All(bones, b => Assert.InRange(b, 0, count - 1));
            cars++;
            if (System.Text.Encoding.Latin1.GetString(data).Contains("engine_smk_0")) named++;
        }
        Assert.Equal((94, 42), (cars, named));
    }

    /// <summary>GU-193: every pack has the same headlight cone record; the bone it hangs on.</summary>
    [GameFact]
    public void Every_car_has_the_same_headlight_cone()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var records = new HashSet<CarDefinition.HeadlightCone>();
        int cars = 0;
        foreach (var e in assets.Entries.Where(e => Path.GetFileName(e.Name).StartsWith("vp_") && e.Name.EndsWith(".dat")).DistinctBy(e => e.Name))
        {
            var pack = loader.Package(e.Name);
            string name = Path.GetFileNameWithoutExtension(e.Name) + ".pck";
            if (pack.Entries.FirstOrDefault(p => Path.GetFileName(p.Name).Equals(name, StringComparison.OrdinalIgnoreCase)) is not { } main) continue;
            var data = pack.Read(main);
            var (bone, r) = CarDefinition.ReadHeadlightCone(data)!.Value;
            var bones = CarDefinition.ReadSkeleton(data)!;
            Assert.Contains(bones[bone].Name.ToLowerInvariant(), new[] { "headlight_cone", "hl_cone", "hlight_cone" });
            records.Add(r);
            cars++;
        }
        Assert.Equal(94, cars);
        // The engine's constants (`mc3::headlight_cone`).
        var one = Assert.Single(records);
        Assert.Equal(((1f, 1f, 1f), 11), (one.Scale, one.Intensity));
        foreach (var (want, got) in new[] { (0f, one.Offset.X), (0.15f, one.Offset.Y), (1.26f, one.Offset.Z), (1.008f, one.HiBeamYScale), (0.91f, one.Sharpness), (1.05f, one.Falloff), (-0.24f, one.AimTweak), (0.2f, one.HiBeamTweak) })
            Assert.Equal(want, got, 0.0001f);
    }

    /// <summary>
    /// GU-112: every rim has a level-1 mesh, and each of its spin-blur materials names the `_m`, `_b1` and `_b2`
    /// textures of one base (FUN_003BD390), all in its own slot.
    /// </summary>
    [GameFact]
    public void Rims_have_a_level_one_mesh_with_three_blur_textures()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var pack = new ModelLoader(assets).Ppf("resources/vehicle/rim.ppf");
        int rims = 0, swaps = 0;
        for (int slot = 0; slot < pack.Slots.Count; slot++)
        {
            if (pack.Meshes(slot).Count == 0) continue;
            rims++;
            var level = ModelLoader.SlotLevel(pack, slot, 1)!;
            Assert.Contains(level, m => m.Matrix == 0);
            Assert.Null(ModelLoader.SlotLevel(pack, slot, 3));
            var data = ModelLoader.RebasedSlot(pack, slot)!;
            var own = pack.Textures(slot).Select(t => t.Name).ToHashSet(StringComparer.OrdinalIgnoreCase);
            foreach (var m in pack.Meshes(slot).Where(m => level.Any(l => l.Header == m.Header)).SelectMany(m => m.Mesh.ToMesh().Materials))
            {
                if (CarDefinition.RimBlurTextures(data, m.ShaderIndex) is not { } blur) continue;
                Assert.All(blur, n => Assert.Contains(n, own));
                if (blur[0] == blur[1]) continue;
                Assert.Equal(new[] { blur[0] + "_b1", blur[0] + "_b2" }, blur[1..]);
                swaps++;
            }
        }
        output.WriteLine($"{rims} rims, {swaps} swapping materials");
        Assert.Equal(183, rims);
        Assert.True(500 < swaps);
    }

    /// <summary>GU-169: the rotor fields of `default.mccarcustom`, and the constructor's values without them.</summary>
    [Fact]
    public void Bike_rotors_read_their_fields()
    {
        var r = ModelLoader.BikeRotors.Parse("type: a\nmcCarCustom {\n  m_hasLeftBrakeRotors_1 0\n  m_hasRightBrakeRotors_0 0\n  m_brakeRotorSizes_0 14.5\n}");
        Assert.Equal(new[] { true, false }, r.Left);
        Assert.Equal(new[] { false, true }, r.Right);
        Assert.Equal(new[] { 14.5f, 10f }, r.Size);
    }

    private sealed class Vec3Near(float eps) : IEqualityComparer<System.Numerics.Vector3>
    {
        public bool Equals(System.Numerics.Vector3 a, System.Numerics.Vector3 b) => System.Numerics.Vector3.Distance(a, b) <= eps;
        public int GetHashCode(System.Numerics.Vector3 v) => 0;
    }
}

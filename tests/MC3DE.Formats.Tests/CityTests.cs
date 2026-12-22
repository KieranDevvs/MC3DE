using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;
using MC3DE.Formats.Textures;

namespace MC3DE.Formats.Tests;

public class CityTests
{
    private const string City = "resources/city/atlanta_midnight_clear";

    /// <summary>GU-189: Atlanta's animated signs list 2 to 4 textures at 0 to 7 frames a second; the props hold the cards.</summary>
    [GameFact]
    public void City_signs_and_cards_carry_their_motion()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var materials = new CityMaterials(assets.Read(assets.Entries.First(e => e.Name == City + ".pck")));
        var signs = Enumerable.Range(0, 1329).Select(id => materials.Shader(id)).Where(s => s is { Frames.Count: > 0 }).ToList();
        Assert.True(signs.Count >= 10, $"{signs.Count} animated signs");
        Assert.All(signs, s => { Assert.InRange(s!.Frames.Count, 2, 4); Assert.InRange(s.FrameRate, 0, 7); Assert.Equal(s.Frames[0], s.BaseTexture); });

        var props = new ModelLoader(assets).LoadPropLibrary("resources/prop/atlanta_midnight_clear_props.pck");
        Assert.Equal(4, props.Billboards.Count);
        Assert.Single(props.TextureFrames);
    }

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
        // The 18 per-record variant tables, then the sky hat's table (root +0x10).
        Assert.Equal(19, materials.TableCount);
        Assert.Equal(18, materials.SkyTable);
        // Variants really differ: table 0 and the record-chosen tables point at other shader objects for some IDs.
        Assert.Contains(Enumerable.Range(0, 1329), id => materials.ShaderObject(id, 0) != materials.ShaderObject(id, 10));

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
        var shaders = Enumerable.Range(0, 1329).Select(id => materials.Shader(id)).Where(s => s is not null).ToList();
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
            var specular = Enumerable.Range(0, 4096).Select(id => materials.Shader(id)).Where(s => s?.Kind == CityShaderKind.Specular).Distinct().ToList();
            var s = Assert.Single(specular)!;
            Assert.True(s.LayerTexture >= 0 && s.LayerTexture != s.BaseTexture, city);
            Assert.Equal(100 / 128f, s.Tint.W);
            byte[] pass1 = [0xC8, 0x7F, 0x7F, 0x7F, 0x00], pass2 = [0xC8, 0xFF, 0xFF, 0xFF, 0x64];
            Assert.True(data.AsSpan().IndexOf(pass1) >= 0 && data.AsSpan().IndexOf(pass2) >= 0, city);
        }
    }

    /// <summary>
    /// GU-167: every garage prop library carries `garage_lightmap_subtract` materials (alpha 0) and the floor's
    /// `_reflectingground` ones (base alpha kept), each with a light map of its own in the second pass record. The only
    /// other `garage_*` templates are the parked cars' `garage_car_*` (GU-182).
    /// </summary>
    [GameFact]
    public void Garage_libraries_have_their_light_maps()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var libraries = assets.Entries.Where(e => e.Name.StartsWith("resources/prop/") && e.Name.EndsWith("_garage_props.pck")).ToList();
        Assert.Equal(36, libraries.Count);
        foreach (var e in libraries)
        {
            var data = assets.Read(e);
            var materials = new CityMaterials(data, (int)(BitConverter.ToUInt32(data, 0x8C) - BitConverter.ToUInt32(data, 0) + 0x80));
            var ids = Enumerable.Range(0, 4096).Where(id => materials.NamedTemplate(id)?.StartsWith("garage_") == true).ToList();
            Assert.All(ids, id => Assert.Matches("^garage_(car_|lightmap_subtract(_reflectingground)?\\.)", materials.NamedTemplate(id)!));
            ids.RemoveAll(id => materials.NamedTemplate(id)!.StartsWith("garage_car_"));
            var maps = ids.Select(id => materials.Shader(id)!).ToList();
            Assert.All(maps, s => Assert.Equal(CityShaderKind.GarageLightmap, s.Kind));
            Assert.All(maps, s => Assert.True(s.LayerTexture >= 0 && s.LayerTexture != s.BaseTexture, e.Name));
            Assert.Contains(maps, s => s.Tint.W == 0);
            Assert.Contains(maps, s => s.Tint.W == 1);
        }
    }

    /// <summary>GU-183: props drawn by hdr_object keep its states and base colour (the garage's light tubes, the city's lit signs).</summary>
    [GameFact]
    public void Template_props_carry_their_states_and_tint()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var loader = new ModelLoader(assets);
        var garage = loader.LoadPropLibrary("resources/prop/sd_midnight_clear_garage_props.pck");
        var tubes = garage.MaterialStates.Where(kv => kv.Key.Contains("@t5")).ToList();
        Assert.NotEmpty(tubes);
        // blendset normal, alphafunc greater (ATST 6), alpharef 45 (raw; AREF 22, `RenderState::gs_aref`), colorwrite rgba.
        Assert.All(tubes, t => { Assert.Equal(0, t.Value[3]); Assert.Equal(6, t.Value[4]); Assert.Equal(45, t.Value[5]); Assert.Equal(15, t.Value[9]); });
        var city = loader.LoadPropLibrary("resources/prop/atlanta_midnight_clear_props.pck");
        Assert.Contains(city.Tints, t => t.Key.Contains("@t5@tint") && t.Value.X < 1 && t.Value.W == 1);
        Assert.All(city.Tints.Keys.Where(k => k.Contains("@t")), k => Assert.True(k.Contains("@tint") || city.MaterialStates.ContainsKey(k), k));
    }

    /// <summary>GU-182: the garages' parked car keeps its reflections, and its lit passes the raw-byte light factor.</summary>
    [GameFact]
    public void Garage_cars_carry_their_reflections_and_light()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var garage = new ModelLoader(assets).LoadPropLibrary("resources/prop/sd_midnight_clear_garage_props.pck");
        var cars = garage.Layers.Where(l => l.Value.Kind == CityShaderKind.GarageCar).ToList();
        // default_shiny, chrome, carpaint, lit_textured, rubber, colored_glass: (mode, lit).
        Assert.Equal([(0f, 0f), (0f, 1f), (1f, 0f), (2f, 0f), (3f, 0f), (4f, 1f)], cars.Select(c => (c.Value.Tint.X, c.Value.Tint.Y)).Order());
        // carpaint shows its second texture, whose alpha is 0x80 throughout, so pass 1 never shows.
        var paint = cars.Single(c => c.Value.Tint is { X: 0, Y: 0 }).Key;
        var part = garage.Parts.First(p => p.MaterialTextures.Contains(paint));
        var light = part.Mesh.Materials.SelectMany((m, k) => part.MaterialTextures[k] is { } t && garage.Layers.ContainsKey(t) ? m.Triangles : []).Select(i => part.Mesh.Vertices[i].Uv2.X).ToList();
        Assert.All(light, s => Assert.InRange(s, 63 / 255f, 1f));
        Assert.True(light.Count(s => s is 1f or 63 / 255f) > light.Count * 9 / 10);
        // Tokyo's street library parks one too; the city model keeps its layers.
        var tokyo = new ModelLoader(assets).Load("resources/city/tokyo_midnight_clear.pck:city");
        Assert.Contains(tokyo.Layers, l => l.Key.Contains("_props.pck#") && l.Value.Kind == CityShaderKind.GarageCar);
    }

    /// <summary>GU-182: VU program 0's lit branch reads the normal bytes unscaled, so the default light saturates.</summary>
    [Fact]
    public void Parked_car_light_saturates()
    {
        Assert.Equal(63 / 255f, CityMaterials.ParkedCarLight(new(0, -1, 0)));
        Assert.Equal(1f, CityMaterials.ParkedCarLight(new(0, 1, 0)));
        Assert.Equal(1f, CityMaterials.ParkedCarLight(new(0, 0.0101f, 0)), 0.2f);
    }

    /// <summary>Light cards (class 0x13) take their template's basecolor from the compiled state stream at +0x08.</summary>
    [GameFact]
    public void Light_cards_carry_their_basecolor_tint()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var data = assets.Read(assets.Entries.First(e => e.Name == "resources/prop/atlanta_midnight_clear_props.pck"));
        uint baseAddr = BitConverter.ToUInt32(data, 0);
        var materials = new CityMaterials(data, (int)(BitConverter.ToUInt32(data, 0x8C) - baseAddr + 0x80));
        var cards = Enumerable.Range(0, 4096).Select(id => materials.Shader(id)).Where(s => s?.Kind == CityShaderKind.Card).ToList();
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

    /// <summary>
    /// Packet records are 8 bytes (city.md "Mesh format differences from cars"): every VU batch of the city is
    /// reached by some mesh. With the old 16-byte stride 2,948 of Atlanta's 10,893 batches were never decoded.
    /// </summary>
    [GameFact]
    public void Every_city_batch_decodes()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var data = assets.Read(assets.Entries.First(e => e.Name == City + ".pck"));
        int headers = 0;
        for (int o = 0; o + 4 <= data.Length; o += 4)
            if (PckMesh.IsBatchHeader(BitConverter.ToUInt32(data, o))) headers++;
        int batches = PckMesh.FindEmbedded(data).Sum(h => PckMesh.ReadAt(data, h).Materials.Sum(m => m.Batches.Count));
        Assert.Equal(10893, headers);
        Assert.True(batches >= headers - 25, $"{batches} of {headers} batches decoded");   // 25 batches carry no positions
    }

    /// <summary>
    /// Placements (city.md "Placed instances"): the definition is at tag −4 and the matrix alone places it, so the
    /// definition's local centre through the matrix lands on the record's world centre for every placement.
    /// </summary>
    [GameFact]
    public void Placements_land_on_their_world_centre()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var data = assets.Read(assets.Entries.First(e => e.Name == City + ".pck"));
        uint b = BitConverter.ToUInt32(data, 0) - 0x80;
        float F(int o) => BitConverter.ToSingle(data, o);
        int placements = 0;
        for (int o = 0x88; o + 0x60 <= data.Length; o += 8)
        {
            if (BitConverter.ToUInt32(data, o) != ModelLoader.CityPlacementTag) continue;
            int def = (int)(BitConverter.ToUInt32(data, o - 4) - b) + 0x28;
            Assert.Equal(ModelLoader.CityInstanceDefTag, BitConverter.ToUInt32(data, def));
            var lc = new System.Numerics.Vector3(F(def + 4), F(def + 8), F(def + 12));
            var m = new System.Numerics.Matrix4x4(F(o + 0x10), F(o + 0x14), F(o + 0x18), 0, F(o + 0x1C), F(o + 0x20), F(o + 0x24), 0,
                F(o + 0x28), F(o + 0x2C), F(o + 0x30), 0, F(o + 0x34), F(o + 0x38), F(o + 0x3C), 1);
            var world = System.Numerics.Vector3.Transform(lc, m);
            Assert.True((world - new System.Numerics.Vector3(F(o + 0x40), F(o + 0x44), F(o + 0x48))).Length() < 0.01f);
            placements++;
        }
        Assert.Equal(3608, placements);
    }

    /// <summary>The sky hat draws with root +0x10's table (FUN_0025C1E8): its materials are not city table 0's.</summary>
    [GameFact]
    public void Sky_uses_its_own_material_table()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var data = assets.Read(assets.Entries.First(e => e.Name == City + ".pck"));
        var materials = new CityMaterials(data);
        Assert.True(materials.SkyTable >= 0);
        var sky = Enumerable.Range(0, 6).Select(id => materials.Shader(id, materials.SkyTable)?.BaseTexture).ToList();
        var city = Enumerable.Range(0, 6).Select(id => materials.Shader(id, 0)?.BaseTexture).ToList();
        Assert.All(sky, t => Assert.NotNull(t));
        Assert.Empty(sky.Intersect(city));
    }

    /// <summary>The sky hat's two meshes: the first is the main view's sky (FUN_0025BF50, param_5 = 1), the second the
    /// car environment map's (FUN_00562F68, param_5 = 0), each once, with different textures from the same table.</summary>
    [GameFact]
    public void Sky_hat_exports_the_environment_maps_mesh()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var model = new ModelLoader(assets).Load(City + ".pck:city");
        var sky = Assert.Single(model.Parts, p => p.Pass == CityPass.Sky);
        var reflect = Assert.Single(model.Parts, p => p.Pass == CityPass.SkyReflect);
        Assert.NotEqual(sky.MeshPath, reflect.MeshPath);
        Assert.NotEqual(sky.MaterialTextures, reflect.MaterialTextures);
        Assert.Null(reflect.Pvs);
    }

    /// <summary>Every instance and placement part carries its index in the PVS's arrays (root +0x1C, R-06), and the
    /// part's sphere is the PVS entry's (the instance object's centre / the placement's world centre, radius +0x18).</summary>
    [GameFact]
    public void City_parts_carry_their_pvs_index()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var model = new ModelLoader(assets).Load(City + ".pck:city");
        var pvs = model.Parts.Where(p => p.Pvs is not null).ToList();
        Assert.Equal(651, pvs.Where(p => p.Pvs!.Value.Kind == 0).Select(p => p.Pvs!.Value.Index).Distinct().Count());
        Assert.Equal(3608, pvs.Where(p => p.Pvs!.Value.Kind == 1).Select(p => p.Pvs!.Value.Index).Distinct().Count());
        Assert.All(pvs, p => Assert.NotNull(p.Sphere));
        // The sky and the prop library carry none.
        Assert.All(model.Parts.Where(p => p.Pass is CityPass.Sky or CityPass.Prop or CityPass.PropReflect or CityPass.PropGround or CityPass.PropDefault or CityPass.Card), p => Assert.Null(p.Pvs));
        var data = assets.Read(assets.Entries.First(e => e.Name == City + ".pck"));
        uint b = BitConverter.ToUInt32(data, 0);
        int R(uint ptr) => (int)(ptr - b) + 0x80;
        float F(int o) => BitConverter.ToSingle(data, o);
        int root = R(BitConverter.ToUInt32(data, 0x80 + 0x1C));
        foreach (var p in pvs.Where(p => p.Pvs!.Value.Kind == 1))
        {
            int rec = R(BitConverter.ToUInt32(data, R(BitConverter.ToUInt32(data, root + 0x0C)) + 4 * p.Pvs!.Value.Index));
            Assert.Equal(new System.Numerics.Vector4(F(rec + 0x50), F(rec + 0x54), F(rec + 0x58), F(rec + 0x18)), p.Sphere!.Value);
        }
    }
}

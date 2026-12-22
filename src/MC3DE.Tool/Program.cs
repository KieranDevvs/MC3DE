using MC3DE.Tool;
using MC3DE.Formats.Models;
using System.CommandLine;
using MC3DE.Formats.Archives;

var archiveArg = new Argument<FileInfo>("archive") { Description = "Path to a .DAT archive (ASSETS, TEXTURE, STREAMS, BANKS)." };
var filterOpt = new Option<string?>("--filter", "-f") { Description = "Only entries whose name contains this text." };
var outArg = new Argument<DirectoryInfo>("out") { Description = "Output directory." };

// mc3de list <archive>
var list = new Command("list", "List the files in an archive.") { archiveArg, filterOpt };
list.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var filter = r.GetValue(filterOpt);
    long total = 0;
    int shown = 0;
    foreach (var e in archive.Entries)
    {
        if (filter is not null && !e.Name.Contains(filter, StringComparison.OrdinalIgnoreCase)) continue;
        Console.WriteLine($"{e.Index,6} {e.Size,11:N0} {(e.IsCompressed ? "z" : " ")} {e.Name}");
        total += e.Size;
        shown++;
    }
    Console.WriteLine($"{shown:N0} entries, {total:N0} bytes");
});

// mc3de extract <archive> <out>
var extract = new Command("extract", "Extract (and decompress) files from an archive.") { archiveArg, outArg, filterOpt };
extract.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var outDir = r.GetValue(outArg)!.FullName;
    var filter = r.GetValue(filterOpt);
    var matching = archive.Entries
        .Where(e => filter is null || e.Name.Contains(filter, StringComparison.OrdinalIgnoreCase))
        .ToList();
    // ASSETS.DAT stores some files several times (copies near related data to cut DVD seeks).
    // The copies are identical, so write each name once.
    var todo = matching.DistinctBy(e => e.Name, StringComparer.OrdinalIgnoreCase).ToList();
    if (todo.Count < matching.Count)
        Console.WriteLine($"Skipping {matching.Count - todo.Count:N0} duplicate copies.");

    int done = 0;
    Parallel.ForEach(todo, e =>
    {
        var dest = Path.GetFullPath(Path.Combine(outDir, e.Name.Replace('/', Path.DirectorySeparatorChar).TrimEnd(Path.DirectorySeparatorChar)));
        if (!dest.StartsWith(outDir + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException($"Entry escapes output directory: {e.Name}");
        if (e.Name.EndsWith('/')) { Directory.CreateDirectory(dest); return; }
        Directory.CreateDirectory(Path.GetDirectoryName(dest)!);
        File.WriteAllBytes(dest, archive.Read(e));
        int n = Interlocked.Increment(ref done);
        if (n % 1000 == 0) Console.WriteLine($"  {n:N0}/{todo.Count:N0}");
    });
    Console.WriteLine($"Extracted {todo.Count:N0} entries to {outDir}");
});

// mc3de textures <archive> <out>
var allMipsOpt = new Option<bool>("--all-mips") { Description = "Also write each smaller mip level." };
var textures = new Command("textures", "Convert every .tex in an archive to PNG.") { archiveArg, outArg, filterOpt, allMipsOpt };
textures.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var outDir = r.GetValue(outArg)!.FullName;
    var filter = r.GetValue(filterOpt);
    bool allMips = r.GetValue(allMipsOpt);
    var todo = archive.Entries
        .Where(e => e.Name.EndsWith(".tex", StringComparison.OrdinalIgnoreCase))
        .Where(e => filter is null || e.Name.Contains(filter, StringComparison.OrdinalIgnoreCase))
        .DistinctBy(e => e.Name, StringComparer.OrdinalIgnoreCase)
        .ToList();

    int failed = 0;
    Parallel.ForEach(todo, e =>
    {
        try
        {
            var tex = MC3DE.Formats.Textures.Texture.Read(archive.Read(e));
            var basePath = Path.Combine(outDir, Path.ChangeExtension(e.Name, null).Replace('/', Path.DirectorySeparatorChar));
            Directory.CreateDirectory(Path.GetDirectoryName(basePath)!);
            for (int level = 0; level < (allMips ? tex.Mips.Count : 1); level++)
            {
                var (w, h) = tex.MipSize(level);
                MC3DE.Formats.Imaging.PngWriter.Write(level == 0 ? basePath + ".png" : $"{basePath}.mip{level}.png", w, h, tex.ToRgba(level));
            }
        }
        catch (Exception ex) when (ex is InvalidDataException or NotSupportedException)
        {
            Interlocked.Increment(ref failed);
            Console.Error.WriteLine($"{e.Name}: {ex.Message}");
        }
    });
    Console.WriteLine($"Converted {todo.Count - failed:N0} textures to {outDir}{(failed > 0 ? $", {failed} failed" : "")}");
    return failed == 0 ? 0 : 1;
});

// mc3de models <archive> <out>
var lodOpt = new Option<string>("--lod") { Description = "Detail level: high, med, low or vlow.", DefaultValueFactory = _ => "high" };
var models = new Command("models", "Export every model (.type) as OBJ + MTL + PNG textures.") { archiveArg, outArg, filterOpt, lodOpt };
models.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var loader = new MC3DE.Formats.Models.ModelLoader(archive);
    var outDir = r.GetValue(outArg)!.FullName;
    var filter = r.GetValue(filterOpt);
    var lod = r.GetValue(lodOpt)!;
    int ok = 0, warnings = 0;
    foreach (var path in loader.ModelPaths.Where(p => filter is null || p.Contains(filter, StringComparison.OrdinalIgnoreCase)))
    {
        var model = loader.Load(path, lod);
        foreach (var w in model.Warnings) { Console.Error.WriteLine($"{path}: {w}"); warnings++; }
        if (model.Parts.Count == 0) continue;
        var dir = Path.Combine(outDir, Path.GetDirectoryName(path.Replace('/', Path.DirectorySeparatorChar))!);
        MC3DE.Formats.Models.ObjExporter.Export(model, loader, dir, Path.GetFileNameWithoutExtension(path));
        ok++;
    }
    Console.WriteLine($"Exported {ok} models to {outDir}{(warnings > 0 ? $" ({warnings} warnings)" : "")}");
});

// mc3de car <archive> <vp_x.dat>
var packageArg = new Argument<string>("package") { Description = "Car package inside the archive, e.g. vp_corvette_68.dat." };
var carTexOpt = new Option<DirectoryInfo?>("--textures") { Description = "Export the textures resident in the car packs (e.g. vp_<car>_trim) to PNG here." };
var car = new Command("car", "Describe a car package: embedded meshes with LOD and bounds, and its parts.") { archiveArg, packageArg, carTexOpt };
car.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var loader = new MC3DE.Formats.Models.ModelLoader(archive);
    string pkgPath = r.GetValue(packageArg)!;
    // A vp_x.dat package (describe its definitions), or any single .pck path in the archive.
    var pkg = pkgPath.EndsWith(".dat", StringComparison.OrdinalIgnoreCase) ? loader.Package(pkgPath) : null;
    var files = pkg is not null
        ? pkg.Entries.Where(e => e.Name.EndsWith(".pck") && !e.Name.EndsWith(".mesh.pck")).DistinctBy(e => e.Name).Select(e => (e.Name, Read: (Func<byte[]>)(() => pkg.Read(e))))
        : [(pkgPath, () => loader.ReadFile(pkgPath))];
    foreach (var (fileName, read) in files)
    {
        var data = read();
        var e = new { Name = fileName };
        var lods = MC3DE.Formats.Models.CarDefinition.FindLodDescriptors(data);
        Console.WriteLine($"{e.Name}  ({data.Length:N0} bytes)  LOD descriptors: {(lods is null ? "none" : string.Join(", ", lods.Select(l => $"0x{l:x}")))}");
        if (MC3DE.Formats.Models.CarDefinition.ReadShaderTableFull(data) is { } table)
            for (int k = 0; k < table.Count; k++)
                Console.WriteLine($"  shader {k,2}: {table[k].Template,-28} {table[k].Texture ?? "-"}");
        foreach (var (texName, t) in MC3DE.Formats.Models.CarDefinition.ReadPackTextures(data))
        {
            Console.WriteLine($"  texture {texName}: {t.Tex0.Psm} {t.Tex0.Width}x{t.Tex0.Height} at 0x{t.DataOffset:x}");
            if (r.GetValue(carTexOpt) is { } texOut)
            {
                texOut.Create();
                MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(texOut.FullName, $"{Path.GetFileNameWithoutExtension(fileName)}_{texName}.png"), t.Tex0.Width, t.Tex0.Height,
                    MC3DE.Formats.Textures.CityTextures.DecodeRgba(data, t));
            }
        }
        var meshNames = MC3DE.Formats.Models.CarDefinition.MeshNames(data);
        foreach (int h in MC3DE.Formats.Models.PckMesh.FindEmbedded(data))
        {
            var m = MC3DE.Formats.Models.PckMesh.ReadAt(data, h).ToMesh();
            var min = new System.Numerics.Vector3(float.MaxValue); var max = new System.Numerics.Vector3(float.MinValue);
            foreach (var v in m.Vertices) { min = System.Numerics.Vector3.Min(min, v.Position); max = System.Numerics.Vector3.Max(max, v.Position); }
            int lod = lods is null ? -1 : h < lods[1] ? 0 : h < lods[2] ? 1 : 2;
            Console.WriteLine($"  0x{h:x5} lod{lod} mats {m.Materials.Count,2} verts {m.Vertices.Count,5}  min {min:F2}  max {max:F2}  {meshNames.GetValueOrDefault(h)}  shaders {string.Join(",", m.Materials.Select(x => x.ShaderIndex))}");
        }
    }
    if (pkg is not null) Console.WriteLine($"{pkg.Entries.Count(e => e.Name.EndsWith(".mesh.pck"))} part meshes");
});

// mc3de ppf <archive> <path.ppf> <out>
var ppfPathArg = new Argument<string>("ppf") { Description = "Path of a .ppf inside the archive, e.g. resources/vehicle/tire.ppf." };
var ppf = new Command("ppf", "Export the textures in a streamed pf05 pack to PNG.") { archiveArg, ppfPathArg, outArg };
ppf.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    string path = r.GetValue(ppfPathArg)!;
    var entry = archive.Entries.First(e => e.Name.Equals(path, StringComparison.OrdinalIgnoreCase));
    var pack = new PpfPack(archive.Read(entry));
    var outDir = Path.Combine(r.GetValue(outArg)!.FullName, Path.GetFileNameWithoutExtension(path));
    Directory.CreateDirectory(outDir);
    int ok = 0, unsupported = 0;
    var formats = new Dictionary<string, int>();
    for (int s = 0; s < pack.Slots.Count; s++)
    {
        foreach (var t in pack.Textures(s))
        {
            string fmt = t.Tex0.Psm.ToString();
            formats[fmt] = formats.GetValueOrDefault(fmt) + 1;
            try
            {
                var rgba = pack.DecodeRgba(t);
                string name = $"{s:D4}_{t.ObjectOffset:x5}_{t.Name ?? "tex"}_{t.Tex0.Width}x{t.Tex0.Height}.png";
                MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(outDir, name), t.Tex0.Width, t.Tex0.Height, rgba);
                ok++;
            }
            catch (NotSupportedException) { unsupported++; }
        }
    }
    Console.WriteLine($"{pack.Slots.Count} slots, {ok} textures exported, {unsupported} unsupported. Formats: {string.Join(", ", formats.Select(kv => $"{kv.Key} {kv.Value}"))}");
});

// mc3de flash <ASSETS.DAT> <out>
var flash = new Command("flash", "Export the front end's Flash packs (flash/*.pck): bitmaps to PNG and a summary per pack.") { archiveArg, outArg };
flash.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var outRoot = Path.Combine(r.GetValue(outArg)!.FullName, "flash");
    Directory.CreateDirectory(outRoot);
    int packs = 0, bitmaps = 0, failed = 0;
    var kinds = new SortedDictionary<int, int>();
    foreach (var entry in archive.Entries.Where(e => e.Name.StartsWith("flash/", StringComparison.OrdinalIgnoreCase) && e.Name.EndsWith(".pck", StringComparison.OrdinalIgnoreCase)))
    {
        FlashPack pack;
        try { pack = new FlashPack(archive.Read(entry)); }
        catch (InvalidDataException) { failed++; continue; }
        packs++;
        var name = Path.GetFileNameWithoutExtension(entry.Name);
        var dir = Path.Combine(outRoot, name);
        Directory.CreateDirectory(dir);
        var summary = new System.Text.StringBuilder();
        summary.AppendLine($"stage {string.Join(" ", pack.Stage)} rate {pack.FrameRate}");
        foreach (var c in pack.Characters)
        {
            kinds[c.Kind] = kinds.GetValueOrDefault(c.Kind) + 1;
            summary.AppendLine($"char {c.Id} kind {c.Kind}");
            if (c.Kind == 4)
            {
                var b = pack.Bitmap(c);
                MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(dir, $"bitmap_{c.Id}.png"), b.Width, b.Height, b.Rgba);
                bitmaps++;
            }
        }
        var root = pack.Frames(pack.Base);
        for (int f = 0; f < root.Count; f++)
            foreach (var rec in root[f])
            {
                if (rec.Kind is 0 or 1)
                {
                    var pl = pack.Place(rec.Address);
                    summary.AppendLine($"frame {f} place depth {pl.Depth} char {pl.CharacterId} matrix {(pl.Matrix is null ? "-" : string.Join(" ", pl.Matrix))}");
                }
                else summary.AppendLine($"frame {f} record kind {rec.Kind}");
            }
        File.WriteAllText(Path.Combine(dir, "summary.txt"), summary.ToString());
        var scripts = new System.Text.StringBuilder();
        foreach (var (label, code) in FlashScript.All(pack))
        {
            scripts.AppendLine($"== {label}");
            try { foreach (var l in FlashScript.Disassemble(pack, code)) scripts.AppendLine("  " + l); }
            catch (InvalidDataException e) { scripts.AppendLine($"  ! {e.Message}"); }
        }
        File.WriteAllText(Path.Combine(dir, "scripts.txt"), scripts.ToString());
        // Static previews: the root's frame 0, and each sprite the root places drawn at the origin at its last frame
        // (the movies move and animate them with ActionScript, which is not interpreted).
        int sw = Math.Max(1, (int)(pack.Stage[1] - pack.Stage[0])), sh = Math.Max(1, (int)(pack.Stage[3] - pack.Stage[2]));
        try
        {
            var raster = new FlashRaster(pack, sw, sh);
            raster.DrawSprite(pack.Base, 0, FlashRaster.Identity, []);
            MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(dir, "frame0.png"), sw, sh, raster.Rgba);
            // The movie played for 60 frames with its scripts (FlashPlayer; no game-side _global values).
            try
            {
                var player = new FlashPlayer(pack);
                for (int i = 0; i < 60; i++) player.Tick();
                var played = new FlashRaster(pack, sw, sh);
                played.DrawClip(player.Root);
                MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(dir, "played60.png"), sw, sh, played.Rgba);
            }
            catch (Exception e) when (e is InvalidDataException or IndexOutOfRangeException or ArgumentOutOfRangeException) { Console.WriteLine($"{name}: play failed: {e.Message}"); }
            foreach (var (_, (id, _, _)) in raster.DisplayList(pack.Base, 0))
            {
                var c = pack.Characters.FirstOrDefault(x => x.Id == id);
                if (c is null || c.Kind != 2) continue;
                var one = new FlashRaster(pack, sw, sh);
                one.DrawSprite(c.Address, -1, FlashRaster.Identity, []);
                MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(dir, $"sprite_{id}.png"), sw, sh, one.Rgba);
            }
        }
        catch (InvalidDataException e) { Console.WriteLine($"{name}: preview failed: {e.Message}"); }
    }
    Console.WriteLine($"{packs} packs ({failed} not Flash), {bitmaps} bitmaps; characters by kind: {string.Join(", ", kinds.Select(kv => $"{kv.Key}: {kv.Value}"))}");
});

// mc3de streams <STREAMS.DAT> <out>
var limitOpt = new Option<int>("--limit") { Description = "Only the first N streams (0 = all).", DefaultValueFactory = _ => 0 };
var streams = new Command("streams", "Decode RSTM streams (music/speech) from STREAMS.DAT to WAV.") { archiveArg, outArg, limitOpt };
streams.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var outDir = r.GetValue(outArg)!.FullName;
    Directory.CreateDirectory(outDir);
    int limit = r.GetValue(limitOpt);
    var rates = new Dictionary<string, int>();
    int ok = 0, skipped = 0;
    foreach (var e in archive.Entries.Take(limit > 0 ? limit : int.MaxValue))
    {
        var data = archive.Read(e);
        if (MC3DE.Formats.Audio.Rstm.TryRead(data) is not { } rstm) { skipped++; continue; }
        string key = $"{rstm.SampleRate}Hz x{rstm.Channels}";
        rates[key] = rates.GetValueOrDefault(key) + 1;
        var pcm = rstm.Decode(data);
        MC3DE.Formats.Audio.WavWriter.Write(Path.Combine(outDir, $"{e.Index:D4}_{e.Name.TrimStart('#')}.wav"), pcm, rstm.SampleRate, rstm.Channels);
        ok++;
    }
    Console.WriteLine($"Decoded {ok} streams ({skipped} not RSTM). {string.Join(", ", rates.Select(kv => $"{kv.Key}: {kv.Value}"))}");
});

// mc3de banks <BANKS.DAT> <out>
var rateOpt = new Option<int>("--rate") { Description = "Sample rate for exported WAVs (per-sample rates not decoded yet).", DefaultValueFactory = _ => 22050 };
var banks = new Command("banks", "Split sound banks (BANKS.DAT) into individual WAV sounds.") { archiveArg, outArg, rateOpt, filterOpt };
banks.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var outDir = r.GetValue(outArg)!.FullName;
    int rate = r.GetValue(rateOpt);
    var filter = r.GetValue(filterOpt);
    int bankCount = 0, sounds = 0, loops = 0;
    foreach (var e in archive.Entries.Where(e => e.Name.EndsWith(".bnk", StringComparison.OrdinalIgnoreCase))
                 .Where(e => filter is null || e.Name.Contains(filter, StringComparison.OrdinalIgnoreCase)))
    {
        MC3DE.Formats.Audio.SoundBank bank;
        try { bank = new MC3DE.Formats.Audio.SoundBank(archive.Read(e)); }
        catch (InvalidDataException ex) { Console.Error.WriteLine($"{e.Name}: {ex.Message}"); continue; }
        var dir = Path.Combine(outDir, Path.GetFileNameWithoutExtension(e.Name));
        Directory.CreateDirectory(dir);
        foreach (var s in bank.Samples)
        {
            MC3DE.Formats.Audio.WavWriter.Write(Path.Combine(dir, $"{s.Index:D3}{(s.Looping ? "_loop" : "")}.wav"), bank.Decode(s), s.SampleRate > 0 ? s.SampleRate : rate);
            sounds++;
            if (s.Looping) loops++;
        }
        bankCount++;
    }
    Console.WriteLine($"{bankCount} banks, {sounds} sounds ({loops} looping) at {rate} Hz");
});

// mc3de citytex <archive> <path.pck> <out>
var cityPathArg = new Argument<string>("pck") { Description = "Resident city file in the archive, e.g. resources/city/atlanta_midnight_clear.pck." };
var allLevelsOpt = new Option<bool>("--all-levels") { Description = "Also export every mip level k as <name>_L<k>.png." };
var citytex = new Command("citytex", "Export resident city textures (level 0) to PNG.") { archiveArg, cityPathArg, outArg, limitOpt, allLevelsOpt };
citytex.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    string path = r.GetValue(cityPathArg)!;
    var data = archive.Read(archive.Entries.First(e => e.Name.Equals(path, StringComparison.OrdinalIgnoreCase)));
    var outDir = Path.Combine(r.GetValue(outArg)!.FullName, Path.GetFileNameWithoutExtension(path));
    Directory.CreateDirectory(outDir);
    // The matching streamed pack lives in TEXTURE.DAT next to the ASSETS.DAT argument.
    PpfPack? pack = null;
    string texDat = Path.Combine(Path.GetDirectoryName(r.GetValue(archiveArg)!.FullName)!, "TEXTURE.DAT");
    if (File.Exists(texDat))
    {
        using var tex = GameArchive.Open(texDat);
        string ppfName = Path.ChangeExtension(path, ".ppf");
        if (tex.Entries.FirstOrDefault(e => e.Name.Equals(ppfName, StringComparison.OrdinalIgnoreCase)) is { } pe)
            pack = new PpfPack(tex.Read(pe));
    }
    int limit = r.GetValue(limitOpt), ok = 0, streamed = 0, unsupported = 0;
    bool allLevels = r.GetValue(allLevelsOpt);
    foreach (var t in MC3DE.Formats.Textures.CityTextures.Find(data).Where(t => t.Level == 0 || allLevels))
    {
        if (limit > 0 && ok >= limit) break;
        if (t.DataOffset < 0) streamed++;
        try
        {
            var rgba = MC3DE.Formats.Textures.CityTextures.DecodeRgba(data, t, pack);
            MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(outDir, $"{t.ObjectOffset:x6}_{t.Tex0.Psm}_{t.Tex0.Width}x{t.Tex0.Height}{(t.Level > 0 ? "_L" + t.Level : "")}.png"), t.Tex0.Width, t.Tex0.Height, rgba);
            ok++;
        }
        catch (Exception ex) when (ex is NotSupportedException or InvalidDataException or InvalidOperationException) { unsupported++; }
    }
    Console.WriteLine($"{ok} textures exported ({streamed} of them streamed from {(pack is null ? "a missing .ppf" : "the city .ppf")}), {unsupported} failed");
});

// mc3de slots <archive> <path.ppf>
var slots = new Command("slots", "List the slots in a pf05 pack: index, meshes, texture names.") { archiveArg, ppfPathArg };
slots.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    string path = r.GetValue(ppfPathArg)!;
    var pack = new PpfPack(archive.Read(archive.Entries.First(e => e.Name.Equals(path, StringComparison.OrdinalIgnoreCase))));
    for (int s = 0; s < pack.Slots.Count; s++)
    {
        string shape = "";
        if (pack.Meshes(s).Select(m => m.Mesh.ToMesh()).MaxBy(m => m.Vertices.Count) is { } m)
        {
            var min = new System.Numerics.Vector3(float.MaxValue); var max = new System.Numerics.Vector3(float.MinValue);
            foreach (var v in m.Vertices) { min = System.Numerics.Vector3.Min(min, v.Position); max = System.Numerics.Vector3.Max(max, v.Position); }
            var c = (min + max) / 2;
            float outer = Math.Max(max.Y - min.Y, max.Z - min.Z) / 2;
            float inner = m.Vertices.Min(v => new System.Numerics.Vector2(v.Position.Y - c.Y, v.Position.Z - c.Z).Length());
            shape = $"r {outer:F3} inner/outer {inner / outer:F2} width {max.X - min.X:F3}";
        }
        Console.WriteLine($"{s,4} meshes {pack.Meshes(s).Count,2}  {shape}  {string.Join(" ", pack.Textures(s).Select(t => t.Name ?? "?").Distinct())}");
    }
});

// mc3de gltf <archive> <model> <out.glb>
var modelArg = new Argument<string>("model") { Description = "Model to export: a .type path, 'vp_x.dat:car', 'vp_x.dat:rims', or 'resources/city/<name>.pck:city'." };
var glbArg = new Argument<FileInfo>("out") { Description = "Output .glb file." };
var gltf = new Command("gltf", "Export a model, car or city as binary glTF (.glb) for the engine.") { archiveArg, modelArg, glbArg };
gltf.SetAction(r =>
{
    string archivePath = r.GetValue(archiveArg)!.FullName;
    using var archive = GameArchive.Open(archivePath);
    var loader = new ModelLoader(archive) { BakeCityLayers = false };
    string texDat = Path.Combine(Path.GetDirectoryName(archivePath)!, "TEXTURE.DAT");
    using var tex = File.Exists(texDat) ? GameArchive.Open(texDat) : null;
    loader.TextureArchive = tex;
    string name = r.GetValue(modelArg)!;
    var model = loader.Load(name);
    var output = r.GetValue(glbArg)!;
    output.Directory?.Create();
    GltfExporter.Export(model, loader, output.FullName);
    Console.WriteLine($"{name}: {model.Parts.Count} parts, {model.Layers.Count} layered materials -> {output.FullName} ({new FileInfo(output.FullName).Length / 1024:N0} KB)");
    foreach (var w in model.Warnings.Take(10)) Console.WriteLine($"  {w}");
});

var tiresOut = new Argument<DirectoryInfo>("outdir") { Description = "Output directory." };
var tires = new Command("tires", "Export the tyre designs by tire.ppf slot.") { archiveArg, tiresOut };
tires.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var loader = new ModelLoader(archive);
    var dir = r.GetValue(tiresOut)!;
    dir.Create();
    int count = 0;
    // CarConfig.TyreSlot: eleven car designs by eight profiles, then the ten bike tyres at 88 (BikeTyreSlot).
    for (int slot = 0; slot < 98; ++slot)
    {
        var model = loader.LoadTyre(slot);
        if (model.Parts.FirstOrDefault() is not { } part) continue;
        var (min, max) = ModelLoader.Bounds(part.Mesh);
        var centred = part with { Transform = System.Numerics.Matrix4x4.CreateTranslation(-(min + max) / 2) };
        GltfExporter.Export(model with { Parts = model.Parts.Select(p => p with { Transform = centred.Transform }).ToList() }, loader, Path.Combine(dir.FullName, $"tire_{slot}.glb"));
        count++;
    }
    Console.WriteLine($"Exported {count} tyre slots.");
});

// Independent rim files keep one vehicle change from loading every rim texture.
var rimsOut = new Argument<DirectoryInfo>("outdir") { Description = "Output directory." };
var rims = new Command("rims", "Export the shared rim, spinner and car brake meshes by RimMdlIdx / BrakeMdlIdx.") { archiveArg, rimsOut };
rims.SetAction(r =>
{
    string path = r.GetValue(archiveArg)!.FullName;
    using var archive = GameArchive.Open(path);
    string texDat = Path.Combine(Path.GetDirectoryName(path)!, "TEXTURE.DAT");
    using var tex = File.Exists(texDat) ? GameArchive.Open(texDat) : null;
    var loader = new ModelLoader(archive) { BakeCityLayers = false, TextureArchive = tex };
    // Initialise the same material resolver as the stock car export.
    var model = loader.LoadCar("vp_350z_04.dat", rimsOnly: true);
    var dir = r.GetValue(rimsOut)!;
    dir.Create();
    int count = 0;
    foreach (var group in model.Parts.GroupBy(p => p.MeshPath.Split('@')[0]))
    {
        string index = group.Key.Split('#')[1];
        bool brake = group.Key.StartsWith("brake.ppf");
        GltfExporter.Export(model with { Parts = group.ToList() }, loader, Path.Combine(dir.FullName, $"{(brake ? "brake" : "rim")}_{index}.glb"));
        if (!brake) count++;
    }
    Console.WriteLine($"Exported {count} rims and the cars' brakes.");
});

// Rear exhaust tips (C-05): the 64 models of exhaust.ppf, by the config's ExhaustRear.
var exhaustsOut = new Argument<DirectoryInfo>("outdir") { Description = "Output directory." };
var exhausts = new Command("exhausts", "Export the rear exhaust tips by ExhaustRear.") { archiveArg, exhaustsOut };
exhausts.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var loader = new ModelLoader(archive) { BakeCityLayers = false };
    var model = loader.LoadCar("vp_350z_04.dat", tipsOnly: true);
    var dir = r.GetValue(exhaustsOut)!;
    dir.Create();
    // One file: the models share their three materials.
    GltfExporter.Export(model, loader, Path.Combine(dir.FullName, "exhausts.glb"));
    Console.WriteLine($"Exported {model.Parts.Count} exhaust tips.");
});

// The novelty heads (G-12 `getheadj..m`, F-19): shared_tex.ppf slots 17..20 as head_0..3.glb, by DAT_00619D68.
var headsOut = new Argument<DirectoryInfo>("outdir") { Description = "Output directory." };
var heads = new Command("heads", "Export the riders' novelty heads (shared_tex.ppf slots 17-20) as head_N.glb.") { archiveArg, headsOut };
heads.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var loader = new ModelLoader(archive) { BakeCityLayers = false };
    var model = loader.LoadCar("vp_350z_04.dat", headsOnly: true);
    var dir = r.GetValue(headsOut)!;
    dir.Create();
    foreach (var part in model.Parts)
    {
        string index = part.MeshPath.Split('#')[1];
        GltfExporter.Export(model with { Parts = [part] }, loader, Path.Combine(dir.FullName, $"head_{index}.glb"));
    }
    Console.WriteLine($"Exported {model.Parts.Count} heads.");
});

// mc3de riders <archive> <outdir>: the 70 skinned rider models (rider.ppf) as rider_NN.glb, bind pose
var ridersOut = new Argument<DirectoryInfo>("outdir") { Description = "Output directory." };
var riders = new Command("riders", "Export the rider models (resources/vehicle/rider.ppf) as skinned glTF (.glb).") { archiveArg, ridersOut };
riders.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    byte[] Read(string name) => archive.Read(archive.Entries.First(e => e.Name == name));
    var pack = new PpfPack(Read("resources/vehicle/rider.ppf"));
    var blocks = RiderModel.ModelBlocks(Read("resources/vehicle/decal.pck"));
    var dir = r.GetValue(ridersOut)!;
    dir.Create();
    foreach (var (slot, block) in blocks.OrderBy(b => b.Key))
    {
        var model = RiderModel.Read(pack.Slot(slot), block);
        var slotTextures = pack.Textures(slot);
        string path = Path.Combine(dir.FullName, $"rider_{slot:D2}.glb");
        RiderGltf.Export(model, offset =>
        {
            var t = slotTextures.First(t => t.ObjectOffset == offset);
            return (t.Tex0.Width, t.Tex0.Height, pack.DecodeRgba(t));
        }, $"rider_{slot:D2}", path, n =>
        {
            // The shared textures the second passes bind by name (FUN_003B5700 registers `texture/<name>.tex`).
            var entry = archive.Entries.FirstOrDefault(e => e.Name == $"texture/{n}.tex");
            if (entry is null) return null;
            var tex = MC3DE.Formats.Textures.Texture.Read(archive.Read(entry));
            return (tex.Width, tex.Height, tex.ToRgba());
        });
        Console.WriteLine($"rider {slot:D2}: {model.VertexCount} vertices, {model.TriangleCount} triangles, {model.Batches.Count} batches, shaders {string.Join(" ", model.Shaders.Select(s => s.Replace(".shadert", "")))}");
    }
});

// mc3de peds <archive> <outdir>: each city's four pedestrian bodies × three LODs as <city>_<body>_lodN.glb (look 0)
var pedsOut = new Argument<DirectoryInfo>("outdir") { Description = "Output directory." };
var peds = new Command("peds", "Export the pedestrian bodies (resources/city/<city>_peds.pck) as skinned glTF (.glb).") { archiveArg, pedsOut };
peds.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var dir = r.GetValue(pedsOut)!;
    dir.Create();
    foreach (var city in new[] { "atlanta", "detroit", "sd", "tokyo" })
    {
        byte[] pck = archive.Read(archive.Entries.First(e => e.Name == $"resources/city/{city}_peds.pck"));
        var textures = PedModel.ReadTextures(pck);
        foreach (var body in PedModel.ReadBodies(pck))
            for (int lod = 0; lod < body.Lods.Count; lod++)
            {
                var model = body.ToRiderModel(lod, 0, textures);
                string name = $"{city}_{body.Name[3..]}_lod{lod}";
                RiderGltf.Export(model, offset =>
                {
                    var t = textures.Values.First(t => t.ObjectOffset == offset);
                    return (t.Tex0.Width, t.Tex0.Height, MC3DE.Formats.Textures.CityTextures.DecodeRgba(pck, t));
                }, name, Path.Combine(dir.FullName, name + ".glb"));
                Console.WriteLine($"{name}: {model.VertexCount} vertices, {model.TriangleCount} triangles, {model.Batches.Count} batches, textures {string.Join(" ", body.Looks[0])}");
            }
        // The drawn detail level is always 0 (peds.md), in each of the body's looks: look k draws material set k.
        foreach (var body in PedModel.ReadBodies(pck))
            for (int look = 0; look < body.Looks.Count; look++)
            {
                string name = $"{city}_{body.Name[3..]}_look{look}";
                RiderGltf.Export(body.ToRiderModel(0, look, textures), offset =>
                {
                    var t = textures.Values.First(t => t.ObjectOffset == offset);
                    return (t.Tex0.Width, t.Tex0.Height, MC3DE.Formats.Textures.CityTextures.DecodeRgba(pck, t));
                }, name, Path.Combine(dir.FullName, name + ".glb"));
            }
    }
});

// mc3de collision <archive> <city> <out.glb>   e.g. atlanta
var cityNameArg = new Argument<string>("city") { Description = "City name: atlanta, detroit, sd, tokyo." };
var collision = new Command("collision", "Export a city's collision mesh (<city>_bnd.pck) as glTF for the engine.") { archiveArg, cityNameArg, glbArg };
collision.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    string path = $"resources/city/{r.GetValue(cityNameArg)}_bnd.pck";
    var bounds = MC3DE.Formats.Physics.CityBounds.Read(archive.Read(archive.Entries.First(e => e.Name.Equals(path, StringComparison.OrdinalIgnoreCase))));
    var parts = CollisionParts(archive, path, bounds);
    foreach (var b in bounds)
        Console.WriteLine($"bound type {b.Type}: {b.Vertices.Length} vertices, {b.Polygons.Length} polygons, {b.Materials.Length} surfaces, {b.Min} .. {b.Max}");
    var output = r.GetValue(glbArg)!; output.Directory?.Create();
    GltfExporter.Export(new Model($"{path}:collision", new TypeFile { Shaders = [], Lods = [] }, "high", parts, []), new ModelLoader(archive), output.FullName);
    Console.WriteLine($"-> {output.FullName}");
});


// mc3de propphysics <archive> <variant> <out.json>   e.g. atlanta_midnight_clear
var variantArg = new Argument<string>("variant") { Description = "City variant: <city>_<time>_<weather>." };
var jsonArg = new Argument<FileInfo>("out") { Description = "Output JSON." };
var propPhysics = new Command("propphysics", "Export a prop library's physics archetypes and placed bodies (city.md \"Prop physics\") as JSON.") { archiveArg, variantArg, jsonArg };
propPhysics.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var output = r.GetValue(jsonArg)!; output.Directory?.Create();
    Console.WriteLine(WritePropPhysics(archive, r.GetValue(variantArg)!, output.FullName));
});

var racePropDir = new Argument<DirectoryInfo>("out") { Description = "Output directory (e.g. out/engine/props)." };
var racePropPhysics = new Command("racepropphysics", "Export every race prop pack's physics archetypes as <pack>_physics.json (race.md \"Race props\").") { archiveArg, racePropDir };
racePropPhysics.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    Console.WriteLine(WriteRacePropPhysics(archive, r.GetValue(racePropDir)!.FullName));
});

// mc3de propwindows <ASSETS.DAT> <out>   the breakable window's texture of each props library (city.md "Breakable windows")
var propWindowDir = new Argument<DirectoryInfo>("out") { Description = "Output directory (e.g. out/engine)." };
var propWindows = new Command("propwindows", "Export each props library's breakable-window texture (type +0x60 -> +0x30, `a_prop_window`) as <library>_window.png.") { archiveArg, propWindowDir };
propWindows.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var outDir = r.GetValue(propWindowDir)!; outDir.Create();
    int written = 0;
    foreach (var e in archive.Entries.Where(e => e.Name.StartsWith("resources/prop/", StringComparison.OrdinalIgnoreCase) && e.Name.EndsWith("_props.pck", StringComparison.OrdinalIgnoreCase)).DistinctBy(e => e.Name.ToLowerInvariant()))
    {
        if (MC3DE.Formats.Textures.EngineTexture.PropWindow(archive.Read(e)) is not { } t) continue;
        string file = Path.Combine(outDir.FullName, Path.GetFileNameWithoutExtension(e.Name).ToLowerInvariant() + "_window.png");
        MC3DE.Formats.Imaging.PngWriter.Write(file, t.Tex0.Width, t.Tex0.Height, t.Rgba);
        written++;
    }
    Console.WriteLine($"propwindows: {written} window textures -> {outDir.FullName}");
});

// mc3de world <ASSETS.DAT> <out>   every city x time x weather (+ collision) as engine glTF
var worldOut = new Argument<DirectoryInfo>("out") { Description = "Output directory for the engine assets." };
var forceOpt = new Option<bool>("--force") { Description = "Re-export everything, ignoring the up-to-date stamps." };
var worldOnly = new Option<string?>("--only") { Description = "Only one variant, e.g. tokyo_dusk_rainy, or `collision` for the four collision files." };
var world = new Command("world", "Export all four cities in every time/weather variant, plus collision, for the engine.") { archiveArg, worldOut, forceOpt, worldOnly };
world.SetAction(r =>
{
    string archivePath = r.GetValue(archiveArg)!.FullName;
    using var archive = GameArchive.Open(archivePath);
    string texDat = Path.Combine(Path.GetDirectoryName(archivePath)!, "TEXTURE.DAT");
    using var tex = File.Exists(texDat) ? GameArchive.Open(texDat) : null;
    var outDir = r.GetValue(worldOut)!; outDir.Create();
    // Incremental export (P-08): the output is a pure function of the archives and the tool build (the export is
    // deterministic: a re-run is byte-identical), so a variant is skipped when its files exist and were written by
    // the same tool build from the same archives.
    var stamps = new ExportStamps(Path.Combine(outDir.FullName, ".export-stamps.json"), archivePath, texDat, r.GetValue(forceOpt));
    string[] cities = ["atlanta", "detroit", "sd", "tokyo"], times = ["dawn", "dusk", "midnight"], weathers = ["clear", "cloudy", "rainy"];
    int total = cities.Length * times.Length * weathers.Length, done = 0;
    string? only = r.GetValue(worldOnly);
    foreach (var city in cities)
    {
        string bnd = $"resources/city/{city}_bnd.pck";
        string collisionOut = Path.Combine(outDir.FullName, $"{city}_collision.glb");
        if (only is null or "collision" && !stamps.UpToDate(collisionOut))
        {
            var bounds = MC3DE.Formats.Physics.CityBounds.Read(archive.Read(archive.Entries.First(e => e.Name.Equals(bnd, StringComparison.OrdinalIgnoreCase))));
            var parts = CollisionParts(archive, bnd, bounds);
            GltfExporter.Export(new Model($"{bnd}:collision", new TypeFile { Shaders = [], Lods = [] }, "high", parts, []), new ModelLoader(archive), collisionOut);
            stamps.Done(collisionOut);
        }
        foreach (var time in times)
            foreach (var weather in weathers)
            {
                string name = $"{city}_{time}_{weather}";
                if (only is not null && only != name) { done++; continue; }
                string path = $"resources/city/{name}.pck";
                if (!archive.Entries.Any(e => e.Name.Equals(path, StringComparison.OrdinalIgnoreCase))) { Console.WriteLine($"{name}: not on the disc"); done++; continue; }
                string glb = Path.Combine(outDir.FullName, $"{name}.glb"), physics = Path.Combine(outDir.FullName, $"{name}_props_physics.json");
                // The garage's prop library (FUN_00391DC0 loads it in place of the street one when DAT_00619B00 = 5),
                // with the city's colour table.
                string garageLib = $"resources/prop/{name}_garage_props.pck";
                bool hasGarage = archive.Entries.Any(e => e.Name.Equals(garageLib, StringComparison.OrdinalIgnoreCase));
                string garageGlb = Path.Combine(outDir.FullName, $"{name}_garage_props.glb"), garagePhysics = Path.Combine(outDir.FullName, $"{name}_garage_props_physics.json");
                done++;
                if (stamps.UpToDate(glb) && stamps.UpToDate(physics) && (!hasGarage || (stamps.UpToDate(garageGlb) && stamps.UpToDate(garagePhysics)))) { Console.WriteLine($"[{done}/{total}] {name}: up to date"); continue; }
                var loader = new ModelLoader(archive) { BakeCityLayers = false, TextureArchive = tex };
                var model = loader.Load($"{path}:city");
                GltfExporter.Export(model, loader, glb);
                WritePropPhysics(archive, name, physics);
                if (hasGarage)
                {
                    GltfExporter.Export(loader.LoadPropLibrary(garageLib, loader.LastCityColours), loader, garageGlb);
                    WritePropPhysics(archive, $"{name}_garage", garagePhysics);
                    stamps.Done(garageGlb);
                    stamps.Done(garagePhysics);
                }
                stamps.Done(glb);
                stamps.Done(physics);
                Console.WriteLine($"[{done}/{total}] {name}: {model.Parts.Count} parts");
            }
    }
});

// mc3de audio <ASSETS.DAT> <out>   streams (named), sound banks, playlists and engine tables for the engine
var audioOut = new Argument<DirectoryInfo>("out") { Description = "Output directory (e.g. out/engine/audio)." };
var streamList = new Option<bool>("--stream-list") { Description = "List the streams' places in STREAMS.DAT (streams.txt: name, offset, size) instead of copying them." };
var audio = new Command("audio", "Export audio for the engine: named RSTM streams, .mc3bank sound banks, playlists, engine .td tables.") { archiveArg, audioOut, streamList };
audio.SetAction(r =>
{
    string assetsPath = r.GetValue(archiveArg)!.FullName, dir = Path.GetDirectoryName(assetsPath)!;
    var outDir = r.GetValue(audioOut)!.FullName;
    using var assets = GameArchive.Open(assetsPath);
    var names = MC3DE.Formats.Audio.StreamNames.FromPlaylists(assets);

    // Streams: raw RSTM (ADPCM stays compressed), at their playlist path; unnamed ones by hash.
    using (var streamsDat = MC3DE.Formats.Archives.HashArchive.Open(Path.Combine(dir, "STREAMS.DAT")))
    {
        int named = 0;
        var list = r.GetValue(streamList) ? new List<string>() : null;
        for (int i = 0; i < streamsDat.Entries.Count; i++)
        {
            uint hash = streamsDat.NameHashes[i];
            string rel = names.TryGetValue(hash, out var p) ? p.Replace('\\', '/') + ".rstm" : $"_unnamed/{hash:x8}.rstm";
            if (names.ContainsKey(hash)) named++;
            if (list is not null) { list.Add($"streams/{rel}\t{streamsDat.Entries[i].Offset}\t{streamsDat.Entries[i].Size}"); continue; }
            string file = Path.Combine(outDir, "streams", rel);
            Directory.CreateDirectory(Path.GetDirectoryName(file)!);
            File.WriteAllBytes(file, streamsDat.Read(streamsDat.Entries[i]));
        }
        if (list is not null)
        {
            Directory.CreateDirectory(outDir);
            File.WriteAllLines(Path.Combine(outDir, "streams.txt"), list);
        }
        Console.WriteLine($"streams: {streamsDat.Entries.Count} ({named} named)");
    }

    // Playlists and engine sound tables, as text.
    int texts = 0;
    // Also the vehicle audio tunes (tune/vehicle/*.aud*: wheel skids, impacts, big air, wind) -> tune/vehicle/.
    foreach (var e in assets.Entries.Where(e => !e.Name.EndsWith('/') &&
        (e.Name.StartsWith("tune/audio/", StringComparison.OrdinalIgnoreCase) ||
         (e.Name.StartsWith("tune/vehicle/", StringComparison.OrdinalIgnoreCase) && Path.GetExtension(e.Name).StartsWith(".aud", StringComparison.OrdinalIgnoreCase)) ||
         (e.Name.StartsWith("tune/controller/", StringComparison.OrdinalIgnoreCase) && e.Name.EndsWith(".map", StringComparison.OrdinalIgnoreCase)) ||
         e.Name.StartsWith("physicslib/", StringComparison.OrdinalIgnoreCase) ||
         e.Name.StartsWith("audio/loadscreen/", StringComparison.OrdinalIgnoreCase) ||
         (e.Name.StartsWith("tune/camera/", StringComparison.OrdinalIgnoreCase) && (e.Name.EndsWith(".camtrackcs", StringComparison.OrdinalIgnoreCase) || e.Name.EndsWith(".campovcs", StringComparison.OrdinalIgnoreCase) || e.Name.EndsWith(".camfx", StringComparison.OrdinalIgnoreCase))) ||
         (e.Name.StartsWith("audio/banks/", StringComparison.OrdinalIgnoreCase) && e.Name.EndsWith(".td", StringComparison.OrdinalIgnoreCase)))).DistinctBy(e => e.Name))
    {
        // physicslib/ (surface materials, *.physicst + physicslist.txt) is copied for the car simulation.
        string rel = e.Name.StartsWith("audio/banks/", StringComparison.OrdinalIgnoreCase) ? "engines/" + Path.GetFileName(e.Name)
            : e.Name.StartsWith("physicslib/", StringComparison.OrdinalIgnoreCase) ? "physicslib/" + Path.GetFileName(e.Name)
            : e.Name.StartsWith("audio/loadscreen/", StringComparison.OrdinalIgnoreCase) ? "loadscreen/" + Path.GetFileName(e.Name)
            : e.Name.StartsWith("tune/camera/", StringComparison.OrdinalIgnoreCase) ? "tune/camera/" + Path.GetFileName(e.Name)
            : e.Name.StartsWith("tune/vehicle/", StringComparison.OrdinalIgnoreCase) ? "tune/vehicle/" + Path.GetFileName(e.Name)
            : e.Name.StartsWith("tune/controller/", StringComparison.OrdinalIgnoreCase) ? "tune/controller/" + Path.GetFileName(e.Name)
            : "tune/" + e.Name["tune/audio/".Length..];
        string file = Path.Combine(outDir, rel);
        Directory.CreateDirectory(Path.GetDirectoryName(file)!);
        File.WriteAllBytes(file, assets.Read(e));
        texts++;
    }
    Console.WriteLine($"tune/playlist/engine table files: {texts}");

    // Car engine-sound data (vehAudio record of each vp_*.dat's main pack) -> vehicles/<vp_name>.json.
    {
        var loader = new MC3DE.Formats.Models.ModelLoader(assets);
        var json = new System.Text.Json.JsonSerializerOptions { WriteIndented = true };
        Directory.CreateDirectory(Path.Combine(outDir, "vehicles"));
        int cars = 0;
        foreach (var e in assets.Entries.Where(e => Path.GetFileName(e.Name).StartsWith("vp_", StringComparison.OrdinalIgnoreCase) && e.Name.EndsWith(".dat", StringComparison.OrdinalIgnoreCase)).DistinctBy(e => e.Name))
        {
            string vp = Path.GetFileNameWithoutExtension(e.Name).ToLowerInvariant();
            var pkg = loader.Package(e.Name);
            var main = pkg.Entries.FirstOrDefault(p => Path.GetFileName(p.Name).Equals(vp + ".pck", StringComparison.OrdinalIgnoreCase));
            if (main is null) continue;
            var va = MC3DE.Formats.Vehicles.VehicleAudio.Read(pkg.Read(main));
            if (va is null) Console.WriteLine($"{vp}: no vehAudio record");
            else File.WriteAllText(Path.Combine(outDir, "vehicles", vp + ".json"), System.Text.Json.JsonSerializer.Serialize(va, json));
            var mainData = pkg.Read(main);
            var physics = MC3DE.Formats.Vehicles.VehiclePhysics.Read(mainData);
            // The collision bound (type-3 hull, model space), for the engine's chassis collider.
            if (physics is not null && MC3DE.Formats.Physics.VehicleBound.Find(mainData) is { } bound)
                physics["Bound"] = new Dictionary<string, object>
                {
                    ["Vertices"] = bound.Vertices.Select(v => new[] { v.X, v.Y, v.Z }).ToArray(),
                    ["Polygons"] = bound.Polygons.Select(p => p.IsTriangle ? new[] { (int)p.A, p.B, p.C } : new[] { (int)p.A, p.B, p.C, p.D }).ToArray(),
                    // Each polygon's stored normal and area word (+0x00 / +0x0C): a blast's force on the hull
                    // (FUN_004A07C0, damage.md "Blasts").
                    ["Normals"] = bound.Polygons.Select(p => new[] { p.Normal.X, p.Normal.Y, p.Normal.Z }).ToArray(),
                    ["Areas"] = bound.Polygons.Select(p => p.Area).ToArray(),
                    // The AABB max (+0x14) and bounding radius (+0x38): the player car's extents and radius as an
                    // obstacle for traffic (vt+0x14 of the player object, 0x51B8A8).
                    ["Max"] = new[] { bound.Max.X, bound.Max.Y, bound.Max.Z },
                    ["Radius"] = MC3DE.Formats.Physics.VehicleBound.Radius(mainData) ?? 0f,
                    // The centroid (+0x20, when byte +6 is set): the Shield's bubble centre (FUN_0046BD48).
                    ["Centroid"] = (object?)MC3DE.Formats.Physics.VehicleBound.Centroid(mainData) ?? Array.Empty<float>(),
                };
            else if (physics is not null) Console.WriteLine($"{vp}: no collision bound");
            if (physics is not null) File.WriteAllText(Path.Combine(outDir, "vehicles", vp + ".physics.json"), System.Text.Json.JsonSerializer.Serialize(physics, json));
            else Console.WriteLine($"{vp}: no car-sim tune");
            if (va is not null) cars++;
        }
        Console.WriteLine($"vehicle audio: {cars} cars");
    }

    // Banks: "MC3B" u32 version 7, u32 samples, u32 sounds,
    // samples x { u32 offset, u32 length, u32 rate, u32 flags (1 = loops) },
    // sounds x { u32 volume (0-127), i32 group (SCREAM voice range), u32 tones, tones x { u32 sample, i32 volume,
    //   i32 pan (degrees), i32 bend down, i32 bend up, u32 ADSR1, u32 ADSR2, u32 flags (tone +0x0E),
    //   i32 priority (tone +0x00) }, u32 grains, grains x { u32 type, u32 data (24 bits), u32 delay (1/240 s), i32 tone, i32 child,
    //   i32 volume, i32 pan, i32 extra } } (an LFO grain's record in child / volume / pan / extra),
    // then the PS-ADPCM data region (offsets relative to it). Sound indices are the ones .td files use.
    // SCREAM's rand() (SCREAM.IRX 0x8FBC, an R250 generator) starts from the 250-word table at 0x10FE0 (its seeding
    // routine 0x8EA8 is never called): exported as scream_rand.bin for the engine's grain sequencer.
    var irx = Path.Combine(dir, "SYSTEM", "SCREAM.IRX");
    if (File.Exists(irx))
    {
        var irxData = File.ReadAllBytes(irx);
        File.WriteAllBytes(Path.Combine(outDir, "scream_rand.bin"), irxData.AsSpan(0xA0 + 0x10FE0, 500).ToArray());
    }
    else Console.WriteLine($"{irx} not found: no scream_rand.bin");
    using var banksDat = GameArchive.Open(Path.Combine(dir, "BANKS.DAT"));
    int bankCount = 0, sounds = 0;
    Directory.CreateDirectory(Path.Combine(outDir, "banks"));
    foreach (var e in banksDat.Entries.Where(e => e.Name.EndsWith(".bnk", StringComparison.OrdinalIgnoreCase)).DistinctBy(e => e.Name))
    {
        var data = banksDat.Read(e);
        var bank = new MC3DE.Formats.Audio.SoundBank(data);
        using var f = File.Create(Path.Combine(outDir, "banks", Path.GetFileNameWithoutExtension(e.Name).ToLowerInvariant() + ".mc3bank"));
        using var w = new BinaryWriter(f);
        w.Write("MC3B"u8); w.Write(7); w.Write(bank.Samples.Count); w.Write(bank.Sounds.Count);
        foreach (var s in bank.Samples) { w.Write(s.Offset); w.Write(s.Length); w.Write(s.SampleRate > 0 ? s.SampleRate : 22050); w.Write(s.Looping ? 1 : 0); }
        foreach (var snd in bank.Sounds)
        {
            w.Write(snd.Volume); w.Write(snd.Group); w.Write(snd.Tones.Count);
            foreach (var t in snd.Tones) { w.Write(t.Sample); w.Write(t.Volume); w.Write(t.Pan); w.Write(t.BendDown); w.Write(t.BendUp); w.Write(t.Adsr1); w.Write(t.Adsr2); w.Write(t.Flags); w.Write(t.Priority); }
            var grains = snd.Grains ?? [];
            w.Write(grains.Count);
            foreach (var g in grains) { w.Write(g.Type); w.Write(g.Data); w.Write(g.Delay); w.Write(g.Tone); w.Write(g.Child); w.Write(g.Volume); w.Write(g.Pan); w.Write(g.Extra); }
        }
        w.Write(data, bank.DataOffset, bank.DataSize);
        bankCount++; sounds += bank.Samples.Count;
    }
    Console.WriteLine($"banks: {bankCount} ({sounds} sounds) -> {outDir}");
});

// mc3de strings <ASSETS.DAT> <out>   every fonts/*.strtbl as <table>.<lang>.json ({ key: text })
var stringsOut = new Argument<DirectoryInfo>("out") { Description = "Output directory." };
var strings = new Command("strings", "Export the localised string tables (fonts/*.strtbl) as JSON per language, and the fonts.") { archiveArg, stringsOut };
strings.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var outDir = r.GetValue(stringsOut)!; outDir.Create();
    foreach (var e in archive.Entries.Where(e => e.Name.EndsWith(".strtbl", StringComparison.OrdinalIgnoreCase)).DistinctBy(e => e.Name))
    {
        var table = MC3DE.Formats.Text.StringTable.Read(archive.Read(e));
        string name = Path.GetFileNameWithoutExtension(e.Name);
        for (int l = 0; l < table.Languages.Count; l++)
        {
            string code = MC3DE.Formats.Text.StringTable.LanguageCodes[l];
            if (code is "pt" || table.Languages[l].Count == 0) continue;   // pt shares the jp block
            var map = table.Keys.Where(k => table.Get(k, l) is not null).ToDictionary(k => k, k => table.Get(k, l)!);
            File.WriteAllText(Path.Combine(outDir.FullName, $"{name}.{code}.json"), System.Text.Json.JsonSerializer.Serialize(map, new System.Text.Json.JsonSerializerOptions { WriteIndented = true, Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping }));
        }
        Console.WriteLine($"{name}: {table.Keys.Count} keys");
    }
    // Fonts (fonttex glyph metrics + texture pages, docs/formats/strings.md) for the engine's 2D renderer:
    // fonts/<font>.json and fonts/<font>_NN.png (and _NNs.png outline pages).
    var fontDir = Path.Combine(outDir.FullName, "fonts");
    Directory.CreateDirectory(fontDir);
    int fonts = 0, pages = 0;
    foreach (var e in archive.Entries.Where(e => e.Name.StartsWith("fonts/", StringComparison.OrdinalIgnoreCase) && e.Name.EndsWith(".fonttex", StringComparison.OrdinalIgnoreCase)).DistinctBy(e => e.Name))
    {
        var font = MC3DE.Formats.Text.FontTex.Read(archive.Read(e));
        string name = Path.GetFileNameWithoutExtension(e.Name).ToLowerInvariant();
        var json = new
        {
            version = font.Version,
            header = font.Header,
            pages = font.PageCount,
            glyphs = font.Glyphs.Select(g => new[] { g.Char, g.Page, g.X, g.Y, g.Width, g.Height, g.OffsetY, g.AdvanceAdjust }).ToArray(),
        };
        File.WriteAllText(Path.Combine(fontDir, name + ".json"), System.Text.Json.JsonSerializer.Serialize(json));
        fonts++;
        for (int k = 0; k < font.PageCount; k++)
            foreach (var suffix in new[] { "", "s" })
            {
                var tex = archive.Entries.FirstOrDefault(t => t.Name.Equals($"fonts/texture/{name}_{k:D2}{suffix}.tex", StringComparison.OrdinalIgnoreCase));
                if (tex is null) continue;
                var t = MC3DE.Formats.Textures.Texture.Read(archive.Read(tex));
                var (w, h) = t.MipSize(0);
                MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(fontDir, $"{name}_{k:D2}{suffix}.png"), w, h, t.ToRgba(0));
                pages++;
            }
    }
    Console.WriteLine($"fonts: {fonts} ({pages} pages) -> {fontDir}");
});

// mc3de inventory <ASSETS.DAT> <out.md>   every file type with count, size, text/binary and decode status (P-05)
var invOut = new Argument<FileInfo>("out") { Description = "Output Markdown file (e.g. docs/formats/inventory.md)." };
var inventory = new Command("inventory", "Write a table of every file type in an archive with its decode status.") { archiveArg, invOut };
inventory.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    // Decode status per extension: where the reader lives / which doc describes it. Anything absent is "not decoded".
    var status = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
    {
        [".tex"] = "Decoded: `Textures/Texture.cs`, tex.md",
        [".pck"] = "Partial: car packs (`CarDefinition`, `VehiclePhysics`, `VehicleAudio`, `VehicleBound`), city packs (`ModelLoader`, `CityBounds`), part meshes (`PckMesh`); car-definition.md, city.md, mesh-pck.md",
        [".type"] = "Decoded: `Models/TypeFile.cs`, models.md",
        [".mesh"] = "Decoded: `Models/Mesh.cs`, models.md",
        [".skel"] = "Decoded: `Models/Skeleton.cs`, models.md",
        [".carcfg"] = "Decoded: `Vehicles/CarConfig.cs`, car-definition.md",
        [".dat"] = "Decoded: car packages (Dave archives), `Archives/DaveArchive.cs`",
        [".ppf"] = "Decoded: `Archives/PpfPack.cs`, ppf.md",
        [".strtbl"] = "Decoded: `Text/StringTable.cs`, strings.md",
        [".fonttex"] = "Decoded: `Text/FontTex.cs`, strings.md",
        [".csv"] = "Decoded: subtitles, `Text/Subtitles.cs`, strings.md",
        [".camtrackcs"] = "Decoded: engine `camera.rs`, camera.md",
        [".campovcs"] = "Decoded: engine `camera.rs` (POV camera), camera.md",
        [".camfx"] = "Decoded: engine `camfx.rs` (camera effects), camera.md",
        [".physicst"] = "Decoded: engine `carsim/surface.rs`, vehicle-physics.md",
        [".td"] = "Decoded: engine sound tables, audio.md",
        [".play"] = "Decoded: playlists, `Audio/StreamNames.cs`, audio.md",
        [".audwheel"] = "Decoded: engine `wheel_sound.rs`, audio.md",
        [".audimpact"] = "Fields traced, audio.md (not used yet)",
        [".map"] = "Decoded: controller maps, controls.md",
        [".maps"] = "Decoded: controller map lists, controls.md",
        [".shadert"] = "Decoded: shader templates, `ModelLoader`, models.md",
        [".parfileio"] = "Partial: city fog/sky fields, city.md",
        [".xbpmap"] = "Decoded: icon layout CSV, ppf.md",
        [".ipu"] = "Decoded: IPU stills, `Imaging/Ipu.cs`, movies.md",
        [".gt"] = "Decoded: `global_lighting.gt` (ambient + directional), city.md; consumer not traced",
        [".mccolorfilter"] = "Decoded: engine full-screen colour filter, city.md",
        [".txt"] = "Partial: `physicslib/physicslist.txt`, `paintjoblist.txt` (vehicle-physics.md, port-checklist GU-12)",
    };
    var groups = archive.Entries.Where(e => !e.Name.EndsWith('/')).DistinctBy(e => e.Name)
        .GroupBy(e => Path.GetExtension(e.Name).ToLowerInvariant() is { Length: > 0 } x ? x : "(none)")
        .OrderByDescending(g => g.Sum(e => (long)e.Size)).ToList();
    var sb = new System.Text.StringBuilder();
    sb.AppendLine("# ASSETS.DAT file types").AppendLine();
    sb.AppendLine("Generated by `mc3de inventory game/ASSETS.DAT docs/formats/inventory.md` (P-05); do not edit by hand,");
    sb.AppendLine("update the status list in `src/MC3DE.Tool/Program.cs` and regenerate. \"Text\" means the first file of the type is");
    sb.AppendLine("printable ASCII (most tune files are the game's `name: value` text format).").AppendLine();
    int decoded = 0;
    sb.AppendLine("| Type | Files | Bytes | Kind | Example | Status |").AppendLine("|---|---:|---:|---|---|---|");
    foreach (var g in groups)
    {
        var first = g.First();
        var data = archive.Read(first);
        bool text = data.Length > 0 && data.Take(512).All(b => b is 9 or 10 or 13 || (b >= 32 && b < 127));
        string st = status.TryGetValue(g.Key, out var v) ? v : "Not decoded";
        if (status.ContainsKey(g.Key)) decoded++;
        sb.AppendLine($"| `{g.Key}` | {g.Count():N0} | {g.Sum(e => (long)e.Size):N0} | {(text ? "text" : "binary")} | `{first.Name}` | {st} |");
    }
    sb.AppendLine().AppendLine($"{groups.Count} types, {decoded} with a reader or traced layout.");
    var output = r.GetValue(invOut)!;
    output.Directory?.Create();
    File.WriteAllText(output.FullName, sb.ToString().ReplaceLineEndings(((char)10).ToString()));
    Console.WriteLine($"{groups.Count} types ({decoded} decoded/partial) -> {output.FullName}");
});

// mc3de hud <ASSETS.DAT> <out>   HUD textures (texture/hud_*.tex and the splash messages texture/msg_*.tex, not the
// _proxy stand-ins) as PNG for the engine
var hudOut = new Argument<DirectoryInfo>("out") { Description = "Output directory (e.g. out/engine/hud)." };
var hud = new Command("hud", "Export the HUD textures (texture/hud_*.tex) as PNG for the engine.") { archiveArg, hudOut };
hud.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var outDir = r.GetValue(hudOut)!; outDir.Create();
    int n = 0;
    foreach (var e in archive.Entries.Where(e => (e.Name.StartsWith("texture/hud_", StringComparison.OrdinalIgnoreCase) || e.Name.StartsWith("texture/msg_", StringComparison.OrdinalIgnoreCase)) && e.Name.EndsWith(".tex", StringComparison.OrdinalIgnoreCase) && !e.Name.EndsWith("_proxy.tex", StringComparison.OrdinalIgnoreCase)).DistinctBy(e => e.Name))
    {
        var t = MC3DE.Formats.Textures.Texture.Read(archive.Read(e));
        var (w, h) = t.MipSize(0);
        MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(outDir.FullName, Path.GetFileNameWithoutExtension(e.Name).ToLowerInvariant() + ".png"), w, h, t.ToRgba(0));
        n++;
    }
    Console.WriteLine($"hud textures: {n} -> {outDir.FullName}");
});

// mc3de screens <ASSETS.DAT> <out>   IPU stills (texture/*.ipu: loading and legal screens) as PNG
var screensOut = new Argument<DirectoryInfo>("out") { Description = "Output directory (e.g. out/engine/screens)." };
var screens = new Command("screens", "Decode the IPU still images (loading and legal screens) to PNG.") { archiveArg, screensOut };
screens.SetAction(r =>
{
    using var archive = GameArchive.Open(r.GetValue(archiveArg)!.FullName);
    var outDir = r.GetValue(screensOut)!; outDir.Create();
    int n = 0;
    foreach (var e in archive.Entries.Where(e => e.Name.EndsWith(".ipu", StringComparison.OrdinalIgnoreCase)).DistinctBy(e => e.Name))
    {
        var (w, h, rgba) = MC3DE.Formats.Imaging.Ipu.Decode(archive.Read(e));
        MC3DE.Formats.Imaging.PngWriter.Write(Path.Combine(outDir.FullName, Path.GetFileNameWithoutExtension(e.Name).ToLowerInvariant() + ".png"), w, h, rgba);
        n++;
    }
    Console.WriteLine($"screens: {n} -> {outDir.FullName}");
});

// mc3de movies <VIDEO dir> <out> [--mkv]   PSS movies -> MPEG-2 video (.m2v) + 48 kHz stereo WAV (F-110)
var videoArg = new Argument<DirectoryInfo>("video") { Description = "The disc's VIDEO folder." };
var moviesOut = new Argument<DirectoryInfo>("out") { Description = "Output directory (e.g. out/engine/movies)." };
var mkvOpt = new Option<bool>("--mkv") { Description = "Also mux each movie into .mkv with ffmpeg (stream copy, no re-encode)." };
var mjvOpt = new Option<bool>("--engine") { Description = "Also write the engine's frame file (.mjv: every frame as JPEG, decoded by ffmpeg) and drop the .m2v." };
var resumeMovies = new Option<bool>("--resume") { Description = "With --engine, skip current, complete MJV/WAV pairs." };
var movies = new Command("movies", "Demux the PSS movies: MPEG-2 elementary video and the decoded ADPCM audio as WAV.") { videoArg, moviesOut, mkvOpt, mjvOpt, resumeMovies };
movies.SetAction(r =>
{
    var src = r.GetValue(videoArg)!;
    bool resume = r.GetValue(resumeMovies);
    if (resume && (!r.GetValue(mjvOpt) || r.GetValue(mkvOpt)))
    {
        Console.Error.WriteLine("--resume requires --engine without --mkv.");
        return 1;
    }
    int skipped = 0;
    var outDir = r.GetValue(moviesOut)!; outDir.Create();
    var files = src.GetFiles("*.pss", new EnumerationOptions { RecurseSubdirectories = true, MatchCasing = MatchCasing.CaseInsensitive });
    int rc = 0;
    foreach (var f in files)
    {
        string rel = Path.GetRelativePath(src.FullName, f.FullName);
        string stem = Path.Combine(outDir.FullName, Path.ChangeExtension(rel, null).ToLowerInvariant());
        Directory.CreateDirectory(Path.GetDirectoryName(stem)!);
        if (resume && File.Exists(stem + ".mjv") && File.Exists(stem + ".wav")
            && File.GetLastWriteTimeUtc(stem + ".mjv") >= f.LastWriteTimeUtc
            && File.GetLastWriteTimeUtc(stem + ".wav") >= f.LastWriteTimeUtc)
        {
            using var video = File.OpenRead(stem + ".mjv");
            using var audioFile = File.OpenRead(stem + ".wav");
            if (MC3DE.Formats.Imaging.MovieFrames.CompletePair(video, audioFile))
            {
                skipped++;
                continue;
            }
        }
        var m = MC3DE.Formats.Imaging.Pss.Demux(File.ReadAllBytes(f.FullName));
        File.WriteAllBytes(stem + ".m2v", m.Video);
        var pcm = MC3DE.Formats.Imaging.Pss.DecodeAudio(m);
        MC3DE.Formats.Audio.WavWriter.Write(stem + ".wav", pcm, MC3DE.Formats.Imaging.Pss.AudioRate, 2);
        Console.WriteLine($"{rel}: video {m.Video.Length / 1048576.0:N1} MB, audio {pcm.Length / 2.0 / MC3DE.Formats.Imaging.Pss.AudioRate:N2} s");
        // The raw .m2v carries no timestamps: give ffmpeg the sequence header's frame rate (code 4 = 29.97 on the disc).
        var (fpsNum, fpsDen) = (m.Video[7] & 15) switch { 1 => (24000, 1001), 2 => (24, 1), 3 => (25, 1), 4 => (30000, 1001), 5 => (30, 1), 6 => (50, 1), 7 => (60000, 1001), _ => (60, 1) };
        string fps = $"{fpsNum}/{fpsDen}";
        if (r.GetValue(mjvOpt))
        {
            var psi = new System.Diagnostics.ProcessStartInfo("ffmpeg") { RedirectStandardOutput = true, RedirectStandardError = true, UseShellExecute = false };
            foreach (var a in new[] { "-loglevel", "error", "-r", fps, "-i", stem + ".m2v", "-f", "image2pipe", "-c:v", "mjpeg", "-q:v", "2", "-" }) psi.ArgumentList.Add(a);
            using var p = System.Diagnostics.Process.Start(psi)!;
            var errTask = p.StandardError.ReadToEndAsync();
            var jpeg = new MemoryStream();
            p.StandardOutput.BaseStream.CopyTo(jpeg);
            p.WaitForExit();
            if (p.ExitCode != 0) { Console.Error.WriteLine($"ffmpeg failed for {rel}: {errTask.Result}"); rc = 1; continue; }
            int w = (m.Video[4] << 4) | (m.Video[5] >> 4), h = ((m.Video[5] & 15) << 8) | m.Video[6];
            using (var o = File.Create(stem + ".mjv")) MC3DE.Formats.Imaging.MovieFrames.Write(o, w, h, fpsNum, fpsDen, jpeg.ToArray());
            File.Delete(stem + ".m2v");
        }
        if (r.GetValue(mkvOpt) && File.Exists(stem + ".m2v"))
        {
            var psi = new System.Diagnostics.ProcessStartInfo("ffmpeg") { RedirectStandardError = true, UseShellExecute = false };
            foreach (var a in new[] { "-y", "-loglevel", "error", "-fflags", "+genpts", "-r", fps, "-i", stem + ".m2v", "-i", stem + ".wav", "-c", "copy", stem + ".mkv" }) psi.ArgumentList.Add(a);
            using var p = System.Diagnostics.Process.Start(psi)!;
            string err = p.StandardError.ReadToEnd();
            p.WaitForExit();
            if (p.ExitCode != 0) { Console.Error.WriteLine($"ffmpeg failed for {rel}: {err}"); rc = 1; }
        }
    }
    Console.WriteLine($"movies: {files.Length} ({skipped} up to date) -> {outDir.FullName}");
    return rc;
});

// mc3de setup <iso> [--game game] [--out out/engine]   validate the disc, extract it, run every engine export (P-06)
var isoArg = new Argument<FileInfo>("iso") { Description = "Disc image of Midnight Club 3: DUB Edition Remix, PAL (SLES-53717)." };
var gameOpt = new Option<DirectoryInfo>("--game") { Description = "Where to extract the disc.", DefaultValueFactory = _ => new DirectoryInfo("game") };
var engineOpt = new Option<DirectoryInfo>("--out") { Description = "Where to write the engine assets.", DefaultValueFactory = _ => new DirectoryInfo(Path.Combine("out", "engine")) };
var checkOnlyOpt = new Option<bool>("--check-only") { Description = "Only validate the disc." };
var setupMovies = new Option<bool>("--movies") { Description = "Include resumable engine movie export (requires ffmpeg)." };
// The browser build (PC-09) keeps only the shared files and makes the rest from the disc image as the engine opens them.
var onDemandOpt = new Option<bool>("--on-demand") { Description = "Export only the shared files; list the cities, cars, traffic and race props with the command that makes each (on-demand.txt), and the sound streams' places on the disc." };
var setup = new Command("setup", "One-step setup: validate the disc, extract it and export everything the engine loads.") { isoArg, gameOpt, engineOpt, checkOnlyOpt, setupMovies, onDemandOpt };
RootCommand? rootRef = null;
setup.SetAction(r =>
{
    string isoPath = r.GetValue(isoArg)!.FullName;
    using var iso = Ps2Iso.Open(isoPath);
    var cnf = iso.Find("SYSTEM.CNF") is { } c ? System.Text.Encoding.ASCII.GetString(iso.Read(c)) : null;
    if (MC3DE.Formats.Archives.DiscCheck.Problem(cnf, name => iso.Find(name) is { } e ? iso.Read(e) : null) is { } problem)
    {
        Console.Error.WriteLine(problem);
        return 1;
    }
    Console.WriteLine($"Disc OK: {MC3DE.Formats.Archives.DiscCheck.Executable} (SHA-1 {MC3DE.Formats.Archives.DiscCheck.ExecutableSha1}), {iso.Entries.Count} files");
    if (r.GetValue(checkOnlyOpt)) return 0;

    // Extract (files already present with the right size are kept, so a rerun resumes).
    var game = r.GetValue(gameOpt)!; game.Create();
    long total = iso.Entries.Sum(e => e.Size), done = 0;
    foreach (var e in iso.Entries)
    {
        string dest = Path.Combine(game.FullName, e.Path.Replace('/', Path.DirectorySeparatorChar));
        if (File.Exists(dest) && new FileInfo(dest).Length == e.Size) { done += e.Size; continue; }
        Directory.CreateDirectory(Path.GetDirectoryName(dest)!);
        Console.WriteLine($"extract {e.Path} ({e.Size / 1048576.0:N0} MB) [{100.0 * done / Math.Max(1, total):N0}% done]");
        string part = dest + ".part";
        using (var o = File.Create(part)) iso.CopyTo(e, o, n => done += n);
        File.Move(part, dest, overwrite: true);
    }
    Console.WriteLine($"Extracted {iso.Entries.Count} files ({total / 1073741824.0:N2} GB) to {game.FullName}");

    // Engine exports: cities + collision, audio/tunes/car physics, strings, and every car.
    var outDir = r.GetValue(engineOpt)!; outDir.Create();
    string assetsDat = Path.Combine(game.FullName, "ASSETS.DAT");
    var sw = System.Diagnostics.Stopwatch.StartNew();
    int Run(params string[] a) { Console.WriteLine($"> mc3de {string.Join(' ', a)}"); return rootRef!.Parse(a).Invoke(); }
    // on-demand.txt: per line a file and the arguments that make it, tab-separated.
    var later = r.GetValue(onDemandOpt) ? new List<string>() : null;
    void Later(string output, params string[] a) => later!.Add($"{Path.GetRelativePath(outDir.FullName, output).Replace('\\', '/')}\t{string.Join('\t', a)}");
    int rc = 0;
    if (later is null) rc = Run("world", assetsDat, outDir.FullName);
    else
    {
        rc = Run("world", assetsDat, outDir.FullName, "--only", "collision");
        using var assets = GameArchive.Open(assetsDat);
        foreach (var e in assets.Entries.Select(e => e.Name.ToLowerInvariant()).Distinct())
            if (e.StartsWith("resources/city/") && Path.GetFileNameWithoutExtension(e) is var name && e.EndsWith(".pck") && name.Split('_') is [_, "dawn" or "dusk" or "midnight", "clear" or "cloudy" or "rainy"])
                foreach (var file in new[] { ".glb", "_props_physics.json", "_garage_props.glb", "_garage_props_physics.json" })
                    Later(Path.Combine(outDir.FullName, name + file), "world", assetsDat, outDir.FullName, "--only", name);
    }
    // Model exports are skipped when already written by this tool build from this disc (P-08, ExportStamps).
    var stamps = new ExportStamps(Path.Combine(outDir.FullName, ".export-stamps.json"), assetsDat, Path.Combine(game.FullName, "TEXTURE.DAT"), false);
    int Gltf(string model, string output)
    {
        if (stamps.UpToDate(output)) { Console.WriteLine($"{Path.GetFileName(output)}: up to date"); return 0; }
        int code = Run("gltf", assetsDat, model, output);
        if (code == 0) stamps.Done(output);
        return code;
    }
    // A model of one car or place: made now, or listed for later.
    int OneGltf(string model, string output)
    {
        if (later is null) return Gltf(model, output);
        Later(output, "gltf", assetsDat, model, output);
        return 0;
    }
    // Whole commands writing a folder: skipped when they finished with the current stamp and the folder exists.
    int Step(string key, string folder, params string[] a)
    {
        if (stamps.StepUpToDate(key, folder)) { Console.WriteLine($"{key}: up to date"); return 0; }
        int code = Run(a);
        if (code == 0) stamps.StepDone(key);
        return code;
    }
    if (r.GetValue(setupMovies))
        rc |= Run("movies", Path.Combine(game.FullName, "VIDEO"), Path.Combine(outDir.FullName, "movies"), "--engine", "--resume");
    rc |= later is null ? Step("audio", Path.Combine(outDir.FullName, "audio"), "audio", assetsDat, Path.Combine(outDir.FullName, "audio"))
        : Run("audio", assetsDat, Path.Combine(outDir.FullName, "audio"), "--stream-list");
    rc |= Step("strings", Path.Combine(outDir.FullName, "strings"), "strings", assetsDat, Path.Combine(outDir.FullName, "strings"));
    rc |= Step("hud", Path.Combine(outDir.FullName, "hud"), "hud", assetsDat, Path.Combine(outDir.FullName, "hud"));
    rc |= Step("screens", Path.Combine(outDir.FullName, "screens"), "screens", assetsDat, Path.Combine(outDir.FullName, "screens"));
    // The disc's own files, which the engine reads as they are from out/assets: tunes, shader templates, flash packs,
    // city packs, animations, cutscenes, bounds, road graphs. All of them: a list of folders goes out of date unseen.
    if (later is null) rc |= Step("extract", Path.Combine(outDir.Parent?.FullName ?? outDir.FullName, "assets"), "extract", assetsDat, Path.Combine(outDir.Parent?.FullName ?? outDir.FullName, "assets"));
    else
    {
        // assets.txt: name, offset in ASSETS.DAT, size, stored size (raw DEFLATE when it is another).
        using var assets = GameArchive.Open(assetsDat);
        File.WriteAllLines(Path.Combine(outDir.FullName, "assets.txt"), assets.Entries.Where(e => !e.Name.EndsWith('/'))
            .DistinctBy(e => e.Name, StringComparer.OrdinalIgnoreCase).Select(e => $"{e.Name}\t{e.Offset}\t{e.Size}\t{(e.IsCompressed ? e.StoredSize : e.Size)}"));
    }
    // The effects' and icons' loose textures, as out/png.
    string pngDir = Path.Combine(outDir.Parent?.FullName ?? outDir.FullName, "png");
    rc |= Step("textures", pngDir, "textures", assetsDat, pngDir);
    // Road reflectors (F-44): the stud model.
    rc |= Gltf("fx/fx_reflector/fx_reflector.type", Path.Combine(outDir.FullName, "fx_reflector.glb"));
    // Race markers (X-12): the models FUN_003C9758 loads for the checkpoints, the CTF flag and the opponent icon.
    foreach (var fx in new[] { "checkpoint_arrow", "ctf_flag", "fx_opponent_icon", "checkpoint_flare", "checkpoint_flaretop", "checkpoint_flare_short" })
        rc |= Gltf($"fx/{fx}/{fx}.type", Path.Combine(outDir.FullName, fx + ".glb"));
    // Race props (W-04, race.md "Race props"): every non-library prop pack (`<city>_<time>_<weather>_<name>.pck`: the
    // autocross layout packs and the single-prop packs the `.rac` bangers name) as props/<pack>.glb, each type a part
    // named `<type>@0x<mesh>`. The few packs without a mesh are reported and skipped.
    List<string> propPacks;
    using (var assets = GameArchive.Open(assetsDat))
        propPacks = assets.Entries.Select(e => e.Name)
            .Where(n => n.StartsWith("resources/prop/", StringComparison.OrdinalIgnoreCase) && n.EndsWith(".pck", StringComparison.OrdinalIgnoreCase) && !n.EndsWith("_props.pck", StringComparison.OrdinalIgnoreCase))
            .Distinct(StringComparer.OrdinalIgnoreCase).Order().ToList();
    Directory.CreateDirectory(Path.Combine(outDir.FullName, "props"));
    int propFailures = 0;
    foreach (var pack in propPacks)
        if (OneGltf($"{pack}:prop", Path.Combine(outDir.FullName, "props", Path.GetFileNameWithoutExtension(pack).ToLowerInvariant() + ".glb")) != 0) propFailures++;
    // Their physics archetypes (props/<pack>_physics.json, no bodies): the engine makes a body per banger.
    using (var assets = GameArchive.Open(assetsDat))
        Console.WriteLine(WriteRacePropPhysics(assets, Path.Combine(outDir.FullName, "props")));
    // The breakable windows' texture (W-04): <library>_window.png beside the world's exports.
    rc |= Step("propwindows", outDir.FullName, "propwindows", assetsDat, outDir.FullName);
    if (propFailures > 0) Console.WriteLine($"{propFailures} of {propPacks.Count} prop packs exported nothing (no mesh)");
    // The HUD's 3D arrows (hud.md "3D arrow", FUN_0029C040): the Middle and Classic models.
    foreach (var m in new[] { "hud_arrow_04x_h", "hud_arrow_classic_04x_h" })
        rc |= Gltf($"model/{m}.mod", Path.Combine(outDir.FullName, m + ".glb"));
    // The body chunks (particles.md "Body chunks", FUN_001BF7A8): `model/chunk0..2`, one per chunk buffer.
    foreach (var m in new[] { "chunk0", "chunk1", "chunk2" })
        rc |= Gltf($"model/{m}.mod", Path.Combine(outDir.FullName, m + ".glb"));
    // The traffic's loose parts (traffic.md "Loose parts", FUN_0022D070): `fx/agro_chunk0..2` and agro_chunk0's bound,
    // the records' shared archetype.
    foreach (var m in new[] { "agro_chunk0", "agro_chunk1", "agro_chunk2" })
        rc |= Gltf($"fx/{m}/{m}.type", Path.Combine(outDir.FullName, m + ".glb"));
    // Roar's shockwave ring (damage.md "Explosion draws", FUN_001C04C8: `$/fx/fx_shockwave_roar_2`).
    rc |= Gltf("fx/fx_shockwave_roar_2/fx_shockwave_roar_2.type", Path.Combine(outDir.FullName, "fx_shockwave_roar_2.glb"));
    // The powerup pickups' model (abilities.md "Draw", FUN_00553618: `hud_powerup`).
    rc |= Gltf("model/hud_powerup.mod", Path.Combine(outDir.FullName, "hud_powerup.glb"));
    // The Shield's bubble and Ice's cube (abilities.md "Shield's draw", set up at 0x553738: DAT_00622FDC
    // `fx/powerup_shield`, DAT_00622FD8 `fx/powerup_icecube`).
    // The player's headlight cone (glow.md "Headlight cone", FUN_001D6928).
    foreach (var m in new[] { "powerup_shield", "powerup_icecube", "fx_headlight_cone_car" })
        rc |= Gltf($"fx/{m}/{m}.type", Path.Combine(outDir.FullName, m + ".glb"));
    List<string> trainTypes;
    using (var assets = GameArchive.Open(assetsDat))
        trainTypes = assets.Entries.Where(e => e.Name.StartsWith("tune/city/", StringComparison.OrdinalIgnoreCase) && e.Name.EndsWith(".traintype", StringComparison.OrdinalIgnoreCase))
            .SelectMany(e => System.Text.Encoding.ASCII.GetString(assets.Read(e)).Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries).Where(w => w.StartsWith('"')).Select(w => w.Trim('"')))
            .Distinct(StringComparer.OrdinalIgnoreCase).Order().ToList();
    foreach (var t in trainTypes)
    {
        rc |= OneGltf($"vehicle/{t}/{t}.type", Path.Combine(outDir.FullName, t + ".glb"));
    }
    // Traffic and special vehicles (F-20): every other `vehicle/va_<x>/va_<x>.type` model with its bound; their tunes
    // (tune/traffic/*.vehicle, .mcambientwindow, .density) come with the tune/ extract above.
    List<string> trafficTypes;
    using (var assets = GameArchive.Open(assetsDat))
        trafficTypes = assets.Entries.Select(e => e.Name.ToLowerInvariant())
            .Where(n => n.StartsWith("vehicle/va_") && n.EndsWith(".type") && Path.GetFileNameWithoutExtension(n) == n.Split('/')[1])
            .Select(n => n.Split('/')[1]).Distinct().Except(trainTypes, StringComparer.OrdinalIgnoreCase).Order().ToList();
    foreach (var t in trafficTypes)
    {
        rc |= OneGltf($"vehicle/{t}/{t}.type", Path.Combine(outDir.FullName, t + ".glb"));
    }
    List<string> cars;
    using (var assets = GameArchive.Open(assetsDat))
        cars = assets.Entries.Select(e => Path.GetFileName(e.Name)).Where(n => n.StartsWith("vp_", StringComparison.OrdinalIgnoreCase) && n.EndsWith(".dat", StringComparison.OrdinalIgnoreCase))
            .Select(n => n.ToLowerInvariant()).Distinct().Order().ToList();
    for (int i = 0; i < cars.Count; i++)
    {
        string vp = cars[i];
        Console.WriteLine($"[car {i + 1}/{cars.Count}]");
        rc |= OneGltf(vp + ":car", Path.Combine(outDir.FullName, Path.GetFileNameWithoutExtension(vp) + ".glb"));
    }
    rc |= Step("tires", Path.Combine(outDir.FullName, "tires"), "tires", assetsDat, Path.Combine(outDir.FullName, "tires"));
    rc |= Step("rims", Path.Combine(outDir.FullName, "rims"), "rims", assetsDat, Path.Combine(outDir.FullName, "rims"));
    rc |= Step("exhausts", Path.Combine(outDir.FullName, "exhausts"), "exhausts", assetsDat, Path.Combine(outDir.FullName, "exhausts"));
    // Bike riders (F-19): the 70 skinned rider models (rider.ppf slots, bind pose, per-shader textures) as riders/rider_NN.glb.
    rc |= Step("riders", Path.Combine(outDir.FullName, "riders"), "riders", assetsDat, Path.Combine(outDir.FullName, "riders"));
    // The riders' novelty heads (G-12 `getheadj..m`): shared_tex.ppf slots 17..20 as heads/head_N.glb.
    rc |= Step("heads", Path.Combine(outDir.FullName, "heads"), "heads", assetsDat, Path.Combine(outDir.FullName, "heads"));
    rc |= Step("peds", Path.Combine(outDir.FullName, "peds"), "peds", assetsDat, Path.Combine(outDir.FullName, "peds"));
    if (later is not null) File.WriteAllLines(Path.Combine(outDir.FullName, "on-demand.txt"), later);
    Console.WriteLine($"Exports took {sw.Elapsed.TotalSeconds:N0} s.");
    Console.WriteLine(rc == 0 ? $"Setup complete: run the engine with {Path.Combine(outDir.FullName, "atlanta_midnight_clear.glb")}" : "Setup finished with errors (see above).");
    return rc;
});

// mc3de disc <iso>   validate the disc and list its files as `path<TAB>offset<TAB>size` (PC-09: the browser build reads them in place)
var disc = new Command("disc", "Validate the disc image and list its files with their offsets.") { isoArg };
disc.SetAction(r =>
{
    using var iso = Ps2Iso.Open(r.GetValue(isoArg)!.FullName);
    var cnf = iso.Find("SYSTEM.CNF") is { } c ? System.Text.Encoding.ASCII.GetString(iso.Read(c)) : null;
    if (MC3DE.Formats.Archives.DiscCheck.Problem(cnf, name => iso.Find(name) is { } e ? iso.Read(e) : null) is { } problem)
    {
        Console.Error.WriteLine(problem);
        return 1;
    }
    foreach (var e in iso.Entries) Console.WriteLine($"{e.Path}\t{e.Lba * Ps2Iso.Sector}\t{e.Size}");
    return 0;
});

// mc3de play [--iso iso] [--game game] [--out out/engine] [-- engine args]   the launcher (D-02): runs the one-step setup
// when the engine data is missing (or the disc changed since the last export), then starts the engine on that data.
var playIsoOpt = new Option<FileInfo?>("--iso") { Description = "Disc image to set up from when the engine data is missing." };
var playGameOpt = new Option<DirectoryInfo>("--game") { Description = "Where the disc is (or will be) extracted.", DefaultValueFactory = _ => new DirectoryInfo("game") };
var playOutOpt = new Option<DirectoryInfo>("--out") { Description = "The engine data folder.", DefaultValueFactory = _ => new DirectoryInfo(Path.Combine("out", "engine")) };
var engineArgs = new Argument<string[]>("engine-args") { Description = "Arguments passed to the engine (after --).", Arity = ArgumentArity.ZeroOrMore };
var play = new Command("play", "Launcher: set up the engine data from the disc if needed, then start the engine.") { playIsoOpt, playGameOpt, playOutOpt, engineArgs };
play.SetAction(r =>
{
    var outDir = r.GetValue(playOutOpt)!;
    // The file the engine recognises its data folder by (engine/crates/mc3/src/data.rs MARKER).
    bool ready = File.Exists(Path.Combine(outDir.FullName, "atlanta_collision.glb"));
    if (r.GetValue(playIsoOpt) is { } iso)
    {
        // With a disc given, setup always runs: it resumes extraction and skips exports that are up to date (P-08).
        int code = rootRef!.Parse(["setup", iso.FullName, "--game", r.GetValue(playGameOpt)!.FullName, "--out", outDir.FullName]).Invoke();
        if (code != 0) return code;
    }
    else if (!ready)
    {
        Console.Error.WriteLine($"No engine data in {outDir.FullName}: run `mc3de play --iso <your SLES-53717 disc image>` once to set it up.");
        return 1;
    }
    string? engine = Launcher.FindEngine();
    if (engine is null)
    {
        Console.Error.WriteLine("The engine (mc3) was not found next to mc3de, in engine/target/release or on PATH.");
        return 1;
    }
    var psi = new System.Diagnostics.ProcessStartInfo(engine) { UseShellExecute = false };
    psi.ArgumentList.Add("--data");
    psi.ArgumentList.Add(outDir.FullName);
    foreach (var a in r.GetValue(engineArgs) ?? []) psi.ArgumentList.Add(a);
    Console.WriteLine($"> {engine} {string.Join(' ', psi.ArgumentList)}");
    using var p = System.Diagnostics.Process.Start(psi)!;
    p.WaitForExit();
    return p.ExitCode;
});

var root = new RootCommand("MC3DE tools for Midnight Club 3: DUB Edition Remix data.") { list, extract, textures, models, car, ppf, flash, slots, streams, banks, citytex, gltf, rims, exhausts, tires, riders, heads, peds, collision, propPhysics, racePropPhysics, propWindows, world, audio, strings, setup, inventory, hud, screens, movies, disc, play };
rootRef = root;
return root.Parse(args).Invoke();

// Prop physics JSON for the engine (mc3::props): { archetypes: [{ name, kind, mass, inertia[3], offset[3], shapes: [{ type,
// matrix[16] (row vectors, prop frame), radius, length (capsules), vertices[[3]] (boxes / hulls), surface }] }],
// bodies: [{ archetype, class, index, matrix[16], parts?: [{ archetype, offset[3] }] }] }; a body's render instance is the city
// node named …#prop<class>.<index>@…, its break part j's …#prop<class>.<index>~<j>@…. A polygon shape's surface is its most common polygon material.
static string WritePropPhysics(IGameArchive archive, string variant, string outPath)
{
    string path = $"resources/prop/{variant}_props.pck";
    var entry = archive.Entries.FirstOrDefault(e => e.Name.Equals(path, StringComparison.OrdinalIgnoreCase));
    if (entry is null) return $"{variant}: no prop library";
    var (archetypes, bodies) = MC3DE.Formats.Physics.PropPhysics.ReadLibrary(archive.Read(entry));
    File.WriteAllText(outPath, PropPhysicsJson(archive, archetypes, bodies));
    return $"{variant}: {archetypes.Count} archetypes, {bodies.Count} bodies -> {outPath}";
}

// Every race prop pack's archetypes (PropPhysics.ReadPack) as <dir>/<pack lowercase>_physics.json.
static string WriteRacePropPhysics(IGameArchive archive, string dir)
{
    Directory.CreateDirectory(dir);
    int packs = 0, archetypes = 0;
    foreach (var e in archive.Entries.Where(n => n.Name.StartsWith("resources/prop/", StringComparison.OrdinalIgnoreCase) && n.Name.EndsWith(".pck", StringComparison.OrdinalIgnoreCase) && !n.Name.EndsWith("_props.pck", StringComparison.OrdinalIgnoreCase))
        .DistinctBy(e => e.Name.ToLowerInvariant()))
    {
        var list = MC3DE.Formats.Physics.PropPhysics.ReadPack(archive.Read(e));
        File.WriteAllText(Path.Combine(dir, Path.GetFileNameWithoutExtension(e.Name).ToLowerInvariant() + "_physics.json"), PropPhysicsJson(archive, list, []));
        packs++;
        archetypes += list.Count;
    }
    return $"{packs} race prop packs, {archetypes} archetypes -> {dir}";
}

// The global physics materials by id, none without the list.
static string[] PhysicsMaterialNames(IGameArchive archive) =>
    archive.Entries.FirstOrDefault(e => e.Name.Equals(MC3DE.Formats.Physics.PhysicsMaterials.ListPath, StringComparison.OrdinalIgnoreCase)) is { } list
        ? MC3DE.Formats.Physics.PhysicsMaterials.Names(archive.Read(list))
        : [];

// The prop physics JSON: { archetypes: [...], bodies: [...] } (see WritePropPhysics); a race prop pack's file has no
// bodies, its archetypes named as their types.
static string PropPhysicsJson(IGameArchive archive, IReadOnlyList<MC3DE.Formats.Physics.PropArchetype> archetypes, IReadOnlyList<MC3DE.Formats.Physics.PropBody> bodies)
{
    string[] names = PhysicsMaterialNames(archive);
    string? Surface(uint? id) => id is uint i && i < names.Length ? names[i] : null;
    static System.Text.Json.Nodes.JsonArray M(System.Numerics.Matrix4x4 m) => new(
        m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44);
    var arch = new System.Text.Json.Nodes.JsonArray();
    foreach (var a in archetypes)
    {
        var shapes = new System.Text.Json.Nodes.JsonArray();
        foreach (var sh in a.Shapes)
        {
            var o = new System.Text.Json.Nodes.JsonObject { ["type"] = sh.Type, ["matrix"] = M(sh.Local) };
            if (sh.Type == 1) { o["radius"] = sh.Radius; o["length"] = sh.Length; o["surface"] = Surface(sh.Material); }
            else if (sh.Geometry is { } g)
            {
                if (sh.Material is uint) o["surface"] = Surface(sh.Material);
                o["vertices"] = new System.Text.Json.Nodes.JsonArray(g.Vertices.Select(v => (System.Text.Json.Nodes.JsonNode)new System.Text.Json.Nodes.JsonArray(v.X, v.Y, v.Z)).ToArray());
                // Each polygon's vertex indices (a triangle when the fourth is 0, as the game's polygon layout).
                o["polygons"] = new System.Text.Json.Nodes.JsonArray(g.Polygons.Select(q => (System.Text.Json.Nodes.JsonNode)new System.Text.Json.Nodes.JsonArray((q.IsTriangle ? new[] { q.A, q.B, q.C } : new[] { q.A, q.B, q.C, q.D }).Select(i => (System.Text.Json.Nodes.JsonNode)(int)i).ToArray())).ToArray());
                // A hull's stored normals and area words (+0x00 / +0x0C), for a blast's force (FUN_004A07C0); a box's
                // inline quads are rebuilt by the engine (FUN_0046DB00).
                if (sh.Type == 3)
                {
                    o["normals"] = new System.Text.Json.Nodes.JsonArray(g.Polygons.Select(q => (System.Text.Json.Nodes.JsonNode)new System.Text.Json.Nodes.JsonArray(q.Normal.X, q.Normal.Y, q.Normal.Z)).ToArray());
                    o["areas"] = new System.Text.Json.Nodes.JsonArray(g.Polygons.Select(q => (System.Text.Json.Nodes.JsonNode)q.Area).ToArray());
                }
                if (g.Materials.Length > 0 && g.Polygons.Length > 0)
                    o["surface"] = Surface(g.Polygons.GroupBy(g.MaterialOf).OrderByDescending(x => x.Count()).First().Key);
            }
            shapes.Add(o);
        }
        arch.Add(new System.Text.Json.Nodes.JsonObject
        {
            ["name"] = a.Name, ["kind"] = a.Kind, ["mass"] = a.Mass, ["fixed"] = a.StaysPut, ["gravity"] = a.GravityScale, ["elasticity"] = a.ContactElasticity, ["activation"] = a.ActivationScale,
            ["inertia"] = new System.Text.Json.Nodes.JsonArray(a.Inertia.X, a.Inertia.Y, a.Inertia.Z),
            ["offset"] = new System.Text.Json.Nodes.JsonArray(a.Offset.X, a.Offset.Y, a.Offset.Z), ["shapes"] = shapes,
            ["queries_frozen"] = a.QueriesWhileFrozen, ["composite"] = a.Composite,
            ["bound_min"] = new System.Text.Json.Nodes.JsonArray(a.BoundMin.X, a.BoundMin.Y, a.BoundMin.Z),
            ["bound_max"] = new System.Text.Json.Nodes.JsonArray(a.BoundMax.X, a.BoundMax.Y, a.BoundMax.Z),
            ["centre"] = new System.Text.Json.Nodes.JsonArray(a.Centre.X, a.Centre.Y, a.Centre.Z),
            ["type_frame"] = a.TypeFrame,
            ["sounds"] = new System.Text.Json.Nodes.JsonArray((a.Sounds ?? []).Select(x => (System.Text.Json.Nodes.JsonNode)new System.Text.Json.Nodes.JsonObject
            {
                ["slot"] = x.Slot, ["name"] = x.Name, ["volume"] = x.Volume, ["threshold"] = x.Threshold, ["near"] = x.Near, ["far"] = x.Far, ["exponent"] = x.Exponent,
            }).ToArray()),
        });
        // Damping (FUN_004DB818): each present term as a vec3.
        if (a.Damping is { } dmp)
        {
            var o = new System.Text.Json.Nodes.JsonObject();
            void Put(string k, System.Numerics.Vector3? v) { if (v is { } x) o[k] = new System.Text.Json.Nodes.JsonArray(x.X, x.Y, x.Z); }
            Put("linear_c", dmp.LinearC); Put("linear_v", dmp.LinearV); Put("linear_v2", dmp.LinearV2);
            Put("angular_c", dmp.AngularC); Put("angular_v", dmp.AngularV); Put("angular_v2", dmp.AngularV2);
            arch[^1]!["damping"] = o;
        }
    }
    var body = new System.Text.Json.Nodes.JsonArray(bodies.Select(b =>
    {
        var o = new System.Text.Json.Nodes.JsonObject { ["archetype"] = b.Archetype, ["class"] = b.Class, ["index"] = b.Index, ["matrix"] = M(b.World) };
        // Break parts (city.md "Break parts"): each part's archetype and offset in the parent's frame.
        if (b.Parts is { Count: > 0 } parts)
            o["parts"] = new System.Text.Json.Nodes.JsonArray(parts.Select(p => (System.Text.Json.Nodes.JsonNode)new System.Text.Json.Nodes.JsonObject
                { ["archetype"] = p.Archetype, ["offset"] = new System.Text.Json.Nodes.JsonArray(p.Offset.X, p.Offset.Y, p.Offset.Z) }).ToArray());
        return (System.Text.Json.Nodes.JsonNode)o;
    }).ToArray());
    return new System.Text.Json.Nodes.JsonObject { ["archetypes"] = arch, ["bodies"] = body }.ToJsonString();
}

// Collision glTF parts: one flat-shaded mesh per (bound, surface), named "<bnd>#type<T>#surface=<name>" with the
// surface from the global materials (PhysicsMaterials; the engine reads it from the mesh name).
static List<ModelPart> CollisionParts(IGameArchive archive, string path, IReadOnlyList<MC3DE.Formats.Physics.BoundGeometry> bounds)
{
    string[] names = PhysicsMaterialNames(archive);
    var parts = new List<ModelPart>();
    foreach (var b in bounds)
        foreach (var group in b.TrianglesByMaterial())
        {
            var verts = new List<MeshVertex>();
            foreach (var (i, j, k) in group)
            {
                var n = System.Numerics.Vector3.Normalize(System.Numerics.Vector3.Cross(b.Vertices[j] - b.Vertices[i], b.Vertices[k] - b.Vertices[i]));
                foreach (int v in new[] { i, j, k }) verts.Add(new MeshVertex(b.Vertices[v], n, System.Numerics.Vector4.One, default));
            }
            string surface = group.Key < names.Length ? names[group.Key] : $"mtl{group.Key}";
            var mesh = new Mesh { Vertices = verts, Materials = [new MeshMaterial($"bound{b.Type}", 0, Enumerable.Range(0, verts.Count).ToArray())] };
            parts.Add(new ModelPart($"{path}#type{b.Type}#surface={surface}", mesh, System.Numerics.Matrix4x4.Identity, [null]));
        }
    return parts;
}

static class Launcher
{
    /// The engine executable: beside this tool (a release folder), in a development tree's engine/target/release
    /// (searched up from this tool and the working directory), else `mc3` on PATH.
    public static string? FindEngine()
    {
        string name = OperatingSystem.IsWindows() ? "mc3.exe" : "mc3";
        string beside = Path.Combine(AppContext.BaseDirectory, name);
        if (File.Exists(beside)) return beside;
        foreach (var start in new[] { AppContext.BaseDirectory, Environment.CurrentDirectory })
            for (var d = new DirectoryInfo(start); d is not null; d = d.Parent)
            {
                string dev = Path.Combine(d.FullName, "engine", "target", "release", name);
                if (File.Exists(dev)) return dev;
            }
        foreach (var dir in (Environment.GetEnvironmentVariable("PATH") ?? "").Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries))
        {
            string onPath = Path.Combine(dir, name);
            if (File.Exists(onPath)) return onPath;
        }
        return null;
    }
}

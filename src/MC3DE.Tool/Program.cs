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

var root = new RootCommand("MC3DE tools for Midnight Club 3: DUB Edition Remix data.") { list, extract, textures, models };
return root.Parse(args).Invoke();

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

var root = new RootCommand("MC3DE tools for Midnight Club 3: DUB Edition Remix data.") { list, extract };
return root.Parse(args).Invoke();

namespace MC3DE.Tool;

/// <summary>
/// Up-to-date stamps for incremental exports (P-08): one JSON file per output folder mapping each output's file name to
/// the stamp it was written with. The stamp is the tool build (MC3DE.Formats module version id, which changes with any
/// code change) and each input archive's size and last-write time.
/// </summary>
public sealed class ExportStamps
{
    private readonly string _file;
    private readonly string _stamp;
    private readonly bool _force;
    private readonly Dictionary<string, string> _done;

    public ExportStamps(string file, string archive, string textures, bool force)
        : this(file, [archive, textures], force) { }

    public ExportStamps(string file, string[] inputs, bool force)
    {
        _file = file;
        _force = force;
        var parts = new List<string> { typeof(MC3DE.Formats.Models.ModelLoader).Assembly.ManifestModule.ModuleVersionId.ToString(),
            typeof(ExportStamps).Assembly.ManifestModule.ModuleVersionId.ToString() };
        foreach (var i in inputs)
            parts.Add(File.Exists(i) ? $"{Path.GetFileName(i)}:{new FileInfo(i).Length}:{File.GetLastWriteTimeUtc(i).Ticks}" : $"{Path.GetFileName(i)}:missing");
        _stamp = string.Join("|", parts);
        try { _done = System.Text.Json.JsonSerializer.Deserialize<Dictionary<string, string>>(File.ReadAllText(file)) ?? []; }
        catch (Exception ex) when (ex is IOException or System.Text.Json.JsonException or UnauthorizedAccessException) { _done = []; }
    }

    /// <summary>True when <paramref name="output"/> exists and was written with the current stamp.</summary>
    public bool UpToDate(string output) =>
        !_force && File.Exists(output) && _done.TryGetValue(Path.GetFileName(output), out var s) && s == _stamp;

    /// <summary>True when the step <paramref name="key"/> (a whole command, e.g. `audio`) finished with the current stamp
    /// and its output folder still exists.</summary>
    public bool StepUpToDate(string key, string outputDir) =>
        !_force && Directory.Exists(outputDir) && _done.TryGetValue("step:" + key, out var s) && s == _stamp;

    /// <summary>Records the step <paramref name="key"/> as finished with the current stamp.</summary>
    public void StepDone(string key)
    {
        _done["step:" + key] = _stamp;
        File.WriteAllText(_file, System.Text.Json.JsonSerializer.Serialize(_done));
    }

    /// <summary>Records <paramref name="output"/> as written with the current stamp (saved immediately, so an
    /// interrupted export keeps what it finished).</summary>
    public void Done(string output)
    {
        _done[Path.GetFileName(output)] = _stamp;
        File.WriteAllText(_file, System.Text.Json.JsonSerializer.Serialize(_done));
    }
}


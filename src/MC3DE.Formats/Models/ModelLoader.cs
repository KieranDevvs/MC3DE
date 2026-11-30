using System.Numerics;
using MC3DE.Formats.Archives;
using MC3DE.Formats.Textures;

namespace MC3DE.Formats.Models;

/// <summary>A mesh part placed in model space, with each material's resolved texture path.</summary>
public sealed record ModelPart(string MeshPath, Mesh Mesh, Matrix4x4 Transform, IReadOnlyList<string?> MaterialTextures);

/// <summary>A model assembled from a .type at one LOD level.</summary>
public sealed record Model(string TypePath, TypeFile Type, string Lod, IReadOnlyList<ModelPart> Parts, IReadOnlyList<string> Warnings);

/// <summary>Builds models from ASSETS.DAT: resolves meshes, skeleton bones and textures by name.</summary>
public sealed class ModelLoader
{
    private readonly IGameArchive _archive;
    private readonly Dictionary<string, ArchiveEntry> _byPath;
    private readonly ILookup<string, ArchiveEntry> _byFileName;

    public ModelLoader(IGameArchive archive)
    {
        _archive = archive;
        var files = archive.Entries.Where(e => !e.Name.EndsWith('/')).DistinctBy(e => e.Name, StringComparer.OrdinalIgnoreCase).ToList();
        _byPath = files.ToDictionary(e => e.Name, StringComparer.OrdinalIgnoreCase);
        _byFileName = files.ToLookup(e => Path.GetFileName(e.Name), StringComparer.OrdinalIgnoreCase);
    }

    /// <summary>All .type files: the models available to load.</summary>
    public IEnumerable<string> ModelPaths => _byPath.Keys.Where(k => k.EndsWith(".type", StringComparison.OrdinalIgnoreCase)).Order(StringComparer.Ordinal);

    public byte[] ReadFile(string path) => _archive.Read(_byPath[path]);

    public bool Exists(string path) => _byPath.ContainsKey(path);

    private readonly Dictionary<string, DaveArchive> _packages = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>Opens a nested car package (vp_*.dat) from the main archive, cached.</summary>
    public DaveArchive Package(string packagePath)
    {
        lock (_packages)
        {
            if (!_packages.TryGetValue(packagePath, out var pkg))
                _packages[packagePath] = pkg = DaveArchive.Open(ReadFile(packagePath));
            return pkg;
        }
    }

    /// <summary>Car packages (vp_*.dat) in the main archive.</summary>
    public IEnumerable<string> PackagePaths => _byPath.Keys
        .Where(k => k.StartsWith("vp_", StringComparison.OrdinalIgnoreCase) && k.EndsWith(".dat", StringComparison.OrdinalIgnoreCase))
        .Order(StringComparer.Ordinal);

    /// <summary>
    /// Loadable meshes in a car package: each part "vp_x.dat:part.mesh.pck", and each mesh embedded in the
    /// car definitions (body shell etc.) as "vp_x.dat:vp_x.pck@0x1ba40".
    /// </summary>
    public IEnumerable<string> PartPaths(string packagePath)
    {
        var pkg = Package(packagePath);
        foreach (var e in pkg.Entries.DistinctBy(e => e.Name))
        {
            if (e.Name.EndsWith(".mesh.pck", StringComparison.OrdinalIgnoreCase))
                yield return $"{packagePath}:{e.Name}";
            else if (e.Name.EndsWith(".pck", StringComparison.OrdinalIgnoreCase))
                foreach (int h in PckMesh.FindEmbedded(pkg.Read(e)))
                    yield return $"{packagePath}:{e.Name}@0x{h:x}";
        }
    }

    public Model Load(string typePath, string lod = "high")
    {
        int colon = typePath.IndexOf(".dat:", StringComparison.OrdinalIgnoreCase);
        if (colon > 0) return LoadPart(typePath[..(colon + 4)], typePath[(colon + 5)..]);
        var warnings = new List<string>();
        var type = TypeFile.Read(ReadFile(typePath));
        string dir = DirectoryOf(typePath);

        Skeleton? skel = null;
        if (type.Skeleton is { } skelName && Exists(dir + skelName))
            skel = Skeleton.Read(ReadFile(dir + skelName));

        var level = type.Lods.FirstOrDefault(l => l.Name.Equals(lod, StringComparison.OrdinalIgnoreCase) && l.Parts.Count > 0)
                    ?? type.Lods.FirstOrDefault(l => l.Parts.Count > 0);
        var parts = new List<ModelPart>();
        if (level is null) return new Model(typePath, type, lod, parts, ["No LOD level with meshes."]);

        foreach (var part in level.Parts)
        {
            string meshPath = dir + part.Mesh;
            if (!Exists(meshPath)) { warnings.Add($"Missing mesh {meshPath}"); continue; }
            Mesh mesh;
            try { mesh = Mesh.Read(ReadFile(meshPath)); }
            catch (Exception ex) when (ex is InvalidDataException or NotSupportedException or FormatException)
            {
                warnings.Add($"{meshPath}: {ex.Message}");
                continue;
            }
            var transform = skel is not null && part.Bone < skel.Bones.Count ? skel.WorldTransform(part.Bone) : Matrix4x4.Identity;
            var textures = mesh.Materials
                .Select(m => m.ShaderIndex < type.Shaders.Count ? type.Shaders[m.ShaderIndex].MainTexture : null)
                .Select(t => t is null ? null : ResolveTexture(dir, t, warnings))
                .ToList();
            parts.Add(new ModelPart(meshPath, mesh, transform, textures));
        }
        return new Model(typePath, type, level.Name, parts, warnings);
    }

    /// <summary>Loads one compiled part from a car package (untextured until the car's shader list is decoded).</summary>
    public Model LoadPart(string packagePath, string partName)
    {
        var pkg = Package(packagePath);
        int at = partName.IndexOf('@');
        string file = at < 0 ? partName : partName[..at];
        var entry = pkg.Entries.First(e => e.Name.Equals(file, StringComparison.OrdinalIgnoreCase));
        var data = pkg.Read(entry);
        var mesh = (at < 0 ? PckMesh.Read(data) : PckMesh.ReadAt(data, Convert.ToInt32(partName[(at + 1)..], 16))).ToMesh();
        var part = new ModelPart(partName, mesh, Matrix4x4.Identity, mesh.Materials.Select(_ => (string?)null).ToList());
        var type = new TypeFile { Shaders = [], Lods = [] };
        return new Model($"{packagePath}:{partName}", type, "high", [part], []);
    }

    /// <summary>Finds a texture by name: the model's texture/ folder, then shared folders, then anywhere.</summary>
    public string? ResolveTexture(string modelDir, string name, List<string>? warnings = null)
    {
        foreach (var candidate in new[] { modelDir + "texture/" + name, modelDir + name, "texture/" + name })
            if (Exists(candidate)) return candidate;

        var matches = _byFileName[name].ToList();
        if (matches.Count > 0)
        {
            // Prefer the match sharing the longest directory prefix with the model.
            return matches.MaxBy(e => CommonPrefix(e.Name, modelDir))!.Name;
        }
        warnings?.Add($"Missing texture {name}");
        return null;
    }

    public Texture? LoadTexture(string? path) =>
        path is not null && Exists(path) ? Texture.Read(ReadFile(path)) : null;

    private static string DirectoryOf(string path)
    {
        int slash = path.LastIndexOf('/');
        return slash < 0 ? "" : path[..(slash + 1)];
    }

    private static int CommonPrefix(string a, string b)
    {
        int n = 0;
        while (n < a.Length && n < b.Length && char.ToLowerInvariant(a[n]) == char.ToLowerInvariant(b[n])) n++;
        return n;
    }
}

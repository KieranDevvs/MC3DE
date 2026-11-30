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

    public Model Load(string typePath, string lod = "high")
    {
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

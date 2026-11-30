using System.Globalization;
using MC3DE.Formats.Text;

namespace MC3DE.Formats.Models;

/// <summary>One shader slot: a shader template and the textures it binds ("none" = no texture).</summary>
public sealed record ShaderSlot(string Shader, IReadOnlyList<string> Textures)
{
    /// <summary>
    /// The first real texture, if any. Slots can also hold shader parameters (numbers), "none" and
    /// engine placeholders like __envmap__; some names omit the .tex extension.
    /// </summary>
    public string? MainTexture
    {
        get
        {
            var name = Textures.FirstOrDefault(t => t.EndsWith(".tex", StringComparison.OrdinalIgnoreCase))
                       ?? Textures.FirstOrDefault(t => t != "none" && !t.StartsWith("__", StringComparison.Ordinal) &&
                                                       !double.TryParse(t, NumberStyles.Float, CultureInfo.InvariantCulture, out _));
            return name is null || name.Contains('.') ? name : name + ".tex";
        }
    }
}

/// <summary>A mesh placed on a skeleton bone at one LOD level.</summary>
public sealed record LodPart(string Mesh, int Bone);

/// <summary>A detail level: the parts to draw and the distance it applies up to.</summary>
public sealed record LodLevel(string Name, IReadOnlyList<LodPart> Parts, float Distance);

/// <summary>
/// A .type model definition: shader slots, LOD levels of (mesh, bone) parts, optional skeleton and bone tags.
/// <code>
/// Version: 103
/// shadinggroup { shadinggroup { Count 1 Shaders n { shader.shadert k tex1 .. texk ... } } }
/// lodgroup { mesh { high n mesh bone ... dist  med ...  low ...  vlow ...  center x y z  radius r } }
/// bound { bound file.bnd }   skel { skel file.skel }   bonetag { name index ... }
/// </code>
/// </summary>
public sealed class TypeFile
{
    public required IReadOnlyList<ShaderSlot> Shaders { get; init; }
    public required IReadOnlyList<LodLevel> Lods { get; init; }
    public string? Skeleton { get; init; }
    public IReadOnlyDictionary<string, int> BoneTags { get; init; } = new Dictionary<string, int>();

    public static TypeFile Read(byte[] data) => Read(AgeText.Parse(data));

    public static TypeFile Read(AgeBlock file)
    {
        var r = file.Reader();
        var shaders = new List<ShaderSlot>();
        var lods = new List<LodLevel>();
        string? skel = null;
        var tags = new Dictionary<string, int>(StringComparer.OrdinalIgnoreCase);

        while (!r.AtEnd)
        {
            string key = r.Token();
            switch (key)
            {
                case "Version:": r.Token(); break;
                case "shadinggroup": ReadShading(r.Block(), shaders); break;
                case "lodgroup": ReadLods(r.Block(), lods); break;
                case "skel":
                    var s = r.Block().Reader(); s.Expect("skel"); skel = s.Token(); break;
                case "bonetag":
                    var t = r.Block().Reader();
                    while (!t.AtEnd) { string name = t.Token(); tags[name] = t.Int(); }
                    break;
                default:
                    r.SkipBlockIfPresent(); // bound and other sections not needed yet
                    break;
            }
        }
        return new TypeFile { Shaders = shaders, Lods = lods, Skeleton = skel, BoneTags = tags };
    }

    private static void ReadShading(AgeBlock outer, List<ShaderSlot> shaders)
    {
        // shadinggroup { shadinggroup { Count 1 Shaders n { ... } } } — use the first variant.
        var o = outer.Reader();
        o.Expect("shadinggroup");
        var g = o.Block().Reader();
        while (!g.AtEnd)
        {
            string key = g.Token();
            if (key == "Count") { g.Int(); continue; }
            if (key != "Shaders") { g.SkipBlockIfPresent(); continue; }
            int n = g.Int();
            if (n == 0) { g.SkipBlockIfPresent(); continue; }
            var list = g.Block().Reader();
            for (int i = 0; i < n; i++)
            {
                string shader = list.Token();
                int texCount = list.Int();
                var textures = new List<string>(texCount);
                for (int k = 0; k < texCount; k++) textures.Add(list.Token());
                shaders.Add(new ShaderSlot(shader, textures));
            }
        }
    }

    private static void ReadLods(AgeBlock group, List<LodLevel> lods)
    {
        var g = group.Reader();
        g.Expect("mesh");
        var m = g.Block().Reader();
        while (!m.AtEnd)
        {
            string level = m.Token();
            switch (level)
            {
                case "center": m.Float(); m.Float(); m.Float(); break;
                case "radius": m.Float(); break;
                default:
                    // "high 6 a.mesh 2 b.mesh 4 ... 2.53" or "vlow none 9999.0"
                    string first = m.Token();
                    var parts = new List<LodPart>();
                    if (first != "none")
                    {
                        int count = int.Parse(first, CultureInfo.InvariantCulture);
                        for (int i = 0; i < count; i++) parts.Add(new LodPart(m.Token(), m.Int()));
                    }
                    lods.Add(new LodLevel(level, parts, m.Float()));
                    break;
            }
        }
    }
}

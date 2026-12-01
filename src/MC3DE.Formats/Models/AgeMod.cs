using System.Globalization;
using System.Numerics;

namespace MC3DE.Formats.Models;

/// <summary>
/// Text mesh `model/*.mod` (version 1.10 / 2.00; header FUN_001EBF70, packets FUN_001EEC00). Keys:
/// <code>
/// version: 1.10   verts: n  normals: n  colors: n  tex1s: n  tex2s: n  tangents: n  materials: n  adjuncts: n
/// primitives: n   matrices: n  reskins: n
/// v x y z / n x y z / c r g b a / t1 u v / t2 u v   (one line each, in that order)
/// mtl name { packets: p  primitives: n  textures: t  illum: emit|diffuse  ambient: r g b  diffuse: r g b
///            specular: r g b  texture: i "name" ...  attributes: k ... }
/// (all mtl blocks, then every material's packets in order)
/// packet a b c {  adj v n c t1 t2 x (a lines)  tri i j k | str n i... | stp n i...  mtx i j ... }
/// </code>
/// `adj` maps one packet vertex to indices into the v / n / c / t1 / t2 lists (-1 = none; the sixth field is
/// a matrix/byte value). `tri` is one triangle; `str` and `stp` are both read as triangle strips of n adjunct
/// indices (the first two get the no-draw ADC bit). Colours are 0..1 (the game stores ×128, alpha ×255 halved).
/// </summary>
public sealed class AgeMod
{
    public string Version = "";
    public List<Vector3> Positions = [];
    public List<Vector3> Normals = [];
    public List<Vector4> Colors = [];
    public List<Vector2> Tex1 = [];
    public List<Vector2> Tex2 = [];
    public List<Material> Materials = [];

    public sealed class Material
    {
        public string Name = "";
        public string Illum = "";
        public Vector3 Diffuse;
        public List<string> Textures = [];
        public List<Packet> Packets = [];
    }

    /// <summary>One packet: its adjuncts and triangles (adjunct index triples).</summary>
    public sealed class Packet
    {
        public List<int[]> Adjuncts = [];
        public List<(int A, int B, int C)> Triangles = [];
        /// <summary>`reskin a b w x y z` (skinned packets, count = the header's fourth number): two indices, a weight
        /// and an offset.</summary>
        public List<(int A, int B, float Weight, Vector3 Offset)> Reskins = [];
    }

    public static AgeMod Parse(string text)
    {
        var tokens = Tokenize(text);
        int p = 0;
        string Next() => p < tokens.Count ? tokens[p++] : throw new InvalidDataException("unexpected end of .mod");
        int Int() => int.Parse(Next(), CultureInfo.InvariantCulture);
        float Float() => float.Parse(Next(), CultureInfo.InvariantCulture);
        void Expect(string k) { var t = Next(); if (t != k) throw new InvalidDataException($"expected '{k}', found '{t}'"); }

        var m = new AgeMod();
        Expect("version:");
        m.Version = Next();
        var counts = new Dictionary<string, int>();
        foreach (var k in new[] { "verts:", "normals:", "colors:", "tex1s:", "tex2s:", "tangents:", "materials:", "adjuncts:", "primitives:", "matrices:" })
        {
            Expect(k);
            counts[k] = Int();
        }
        if (p < tokens.Count && tokens[p] == "reskins:") { p++; Int(); }
        for (int i = 0; i < counts["verts:"]; i++) { Expect("v"); m.Positions.Add(new(Float(), Float(), Float())); }
        for (int i = 0; i < counts["normals:"]; i++) { Expect("n"); m.Normals.Add(new(Float(), Float(), Float())); }
        for (int i = 0; i < counts["colors:"]; i++) { Expect("c"); m.Colors.Add(new(Float(), Float(), Float(), Float())); }
        for (int i = 0; i < counts["tex1s:"]; i++) { Expect("t1"); m.Tex1.Add(new(Float(), Float())); }
        for (int i = 0; i < counts["tex2s:"]; i++) { Expect("t2"); m.Tex2.Add(new(Float(), Float())); }
        var packetCounts = new List<int>();
        for (int i = 0; i < counts["materials:"]; i++)
        {
            Expect("mtl");
            var mat = new Material { Name = Next() };
            Expect("{");
            int packets = 0, textures = 0;
            while (true)
            {
                var k = Next();
                if (k == "}") break;
                switch (k)
                {
                    case "packets:": packets = Int(); break;
                    case "primitives:": Int(); break;
                    case "textures:": textures = Int(); break;
                    case "illum:": mat.Illum = Next(); break;
                    case "ambient:": case "specular:": Float(); Float(); Float(); break;
                    case "diffuse:": mat.Diffuse = new(Float(), Float(), Float()); break;
                    case "texture:": Int(); mat.Textures.Add(Next().Trim('"')); break;
                    case "attributes:":
                        int n = Int();
                        for (int a = 0; a < n; a++)
                        {
                            Next(); // name
                            var type = Next();
                            int values = type == "vector" ? 3 : 1;
                            for (int v = 0; v < values; v++) Next();
                        }
                        break;
                    default: throw new InvalidDataException($"unknown material key '{k}'");
                }
            }
            _ = textures;
            m.Materials.Add(mat);
            packetCounts.Add(packets);
        }
        // All `mtl` blocks come first, then every material's packets in material order.
        for (int i = 0; i < m.Materials.Count; i++)
        {
            var mat = m.Materials[i];
            for (int q = 0; q < packetCounts[i]; q++)
            {
                Expect("packet");
                int adjuncts = Int();
                int prims = Int();
                // Then the matrix count and, in skinned files, one more number, up to the '{'.
                while (p < tokens.Count && tokens[p] != "{") p++;
                Expect("{");
                var pk = new Packet();
                for (int a = 0; a < adjuncts; a++)
                {
                    Expect("adj");
                    pk.Adjuncts.Add([Int(), Int(), Int(), Int(), Int(), Int()]);
                }
                while (p < tokens.Count && tokens[p] == "reskin")
                {
                    p++;
                    pk.Reskins.Add((Int(), Int(), Float(), new Vector3(Float(), Float(), Float())));
                }
                for (int r = 0; r < prims; r++)
                {
                    var kind = Next();
                    if (kind == "tri") { pk.Triangles.Add((Int(), Int(), Int())); continue; }
                    if (kind != "str" && kind != "stp") throw new InvalidDataException($"unknown primitive '{kind}'");
                    int count = Int();
                    var idx = new int[count];
                    for (int j = 0; j < count; j++) idx[j] = Int();
                    for (int j = 2; j < count; j++)
                        pk.Triangles.Add((j & 1) == 0 ? (idx[j - 2], idx[j - 1], idx[j]) : (idx[j - 1], idx[j - 2], idx[j]));
                }
                // `mtx i j k ...`: the packet's matrix indices (to the end of the line).
                while (p < tokens.Count && tokens[p] == "mtx")
                {
                    p++;
                    while (p < tokens.Count && int.TryParse(tokens[p], NumberStyles.Integer, CultureInfo.InvariantCulture, out _)) p++;
                }
                Expect("}");
                mat.Packets.Add(pk);
            }
        }
        return m;
    }

    /// <summary>
    /// Expands the packets into a <see cref="Mesh"/>: one vertex per adjunct, one material group per `mtl` (its
    /// first texture name as the material name). Missing normals / colours / UVs default to (0, 1, 0) / white / 0;
    /// colours keep the file's 0..1 scale.
    /// </summary>
    public Mesh ToMesh()
    {
        var vertices = new List<MeshVertex>();
        var materials = new List<MeshMaterial>();
        for (int mi = 0; mi < Materials.Count; mi++)
        {
            var mat = Materials[mi];
            var tris = new List<int>();
            foreach (var pk in mat.Packets)
            {
                int first = vertices.Count;
                foreach (var a in pk.Adjuncts)
                {
                    T At<T>(List<T> list, int i, T fallback) => i >= 0 && i < list.Count ? list[i] : fallback;
                    var uv = At(Tex1, a[3], Vector2.Zero);
                    vertices.Add(new MeshVertex(At(Positions, a[0], Vector3.Zero), At(Normals, a[1], Vector3.UnitY),
                        At(Colors, a[2], Vector4.One), uv, At(Tex2, a[4], uv)));
                }
                foreach (var (x, y, z) in pk.Triangles)
                    if (x != y && y != z && x != z) tris.AddRange([first + x, first + y, first + z]);
            }
            materials.Add(new MeshMaterial(mat.Name, mi, [.. tris]));
        }
        return new Mesh { Vertices = vertices, Materials = materials };
    }

    static List<string> Tokenize(string text)
    {
        var list = new List<string>();
        foreach (var raw in text.Split('\n'))
        {
            var line = raw.Trim();
            int i = 0;
            while (i < line.Length)
            {
                if (char.IsWhiteSpace(line[i])) { i++; continue; }
                if (line[i] == '"')
                {
                    int e = line.IndexOf('"', i + 1);
                    if (e < 0) e = line.Length - 1;
                    list.Add(line[i..(e + 1)]);
                    i = e + 1;
                    continue;
                }
                int s = i;
                while (i < line.Length && !char.IsWhiteSpace(line[i])) i++;
                list.Add(line[s..i]);
            }
        }
        return list;
    }
}

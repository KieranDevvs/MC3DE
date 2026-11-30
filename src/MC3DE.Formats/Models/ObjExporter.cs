using System.Globalization;
using System.Numerics;
using System.Text;
using MC3DE.Formats.Imaging;

namespace MC3DE.Formats.Models;

/// <summary>Writes a <see cref="Model"/> as Wavefront OBJ + MTL with PNG textures.</summary>
public static class ObjExporter
{
    /// <summary>Exports to <paramref name="directory"/>/<paramref name="name"/>.obj, .mtl and textures.</summary>
    public static void Export(Model model, ModelLoader loader, string directory, string name)
    {
        Directory.CreateDirectory(directory);
        var obj = new StringBuilder();
        var mtl = new StringBuilder();
        var ci = CultureInfo.InvariantCulture;
        obj.AppendLine(ci, $"# {model.TypePath} ({model.Lod})");
        obj.AppendLine(ci, $"mtllib {name}.mtl");

        var writtenMaterials = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        int vertexBase = 1;
        foreach (var part in model.Parts)
        {
            obj.AppendLine(ci, $"o {Path.GetFileNameWithoutExtension(part.MeshPath)}");
            Matrix4x4.Invert(part.Transform, out var inv);
            var normalMatrix = Matrix4x4.Transpose(inv);
            foreach (var v in part.Mesh.Vertices)
            {
                var p = Vector3.Transform(v.Position, part.Transform);
                var n = Vector3.Normalize(Vector3.TransformNormal(v.Normal, normalMatrix));
                obj.AppendLine(ci, $"v {p.X:0.######} {p.Y:0.######} {p.Z:0.######}");
                obj.AppendLine(ci, $"vt {v.Uv.X:0.######} {1 - v.Uv.Y:0.######}");
                obj.AppendLine(ci, $"vn {n.X:0.####} {n.Y:0.####} {n.Z:0.####}");
            }

            for (int m = 0; m < part.Mesh.Materials.Count; m++)
            {
                string? texPath = part.MaterialTextures[m];
                string matName = texPath is null ? "untextured" : Path.GetFileNameWithoutExtension(texPath);
                if (writtenMaterials.Add(matName))
                {
                    mtl.AppendLine(ci, $"newmtl {matName}");
                    mtl.AppendLine("Kd 1 1 1");
                    if (texPath is not null && loader.LoadTexture(texPath) is { } tex)
                    {
                        string png = matName + ".png";
                        PngWriter.Write(Path.Combine(directory, png), tex.Width, tex.Height, tex.ToRgba());
                        mtl.AppendLine(ci, $"map_Kd {png}");
                        if (tex.HasAlpha) mtl.AppendLine(ci, $"map_d {png}");
                    }
                    mtl.AppendLine();
                }

                obj.AppendLine(ci, $"usemtl {matName}");
                var t = part.Mesh.Materials[m].Triangles;
                for (int i = 0; i < t.Length; i += 3)
                {
                    int a = t[i] + vertexBase, b = t[i + 1] + vertexBase, c = t[i + 2] + vertexBase;
                    obj.AppendLine(ci, $"f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
                }
            }
            vertexBase += part.Mesh.Vertices.Count;
        }

        File.WriteAllText(Path.Combine(directory, name + ".obj"), obj.ToString());
        File.WriteAllText(Path.Combine(directory, name + ".mtl"), mtl.ToString());
    }
}

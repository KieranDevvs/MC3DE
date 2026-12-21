using System.Buffers.Binary;
using System.Numerics;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json.Nodes;
using MC3DE.Formats.Imaging;

namespace MC3DE.Formats.Models;

/// <summary>
/// Writes a <see cref="RiderModel"/> as a skinned binary glTF in bind pose: one joint node per bone (translation =
/// the bone's local offset, no rotation: every rider euler is zero), inverse bind matrices = −bind position, one
/// primitive per batch with JOINTS_0 / WEIGHTS_0 (three bones, the fourth slot unused). Each shader is a material
/// with its in-slot <c>%0</c> texture (shared runtime textures such as `__envmap__` are left out) and extras
/// <c>{"mc3":{"shader":"rider_skin.shadert","texture":"vp_cj_01_x"}}</c>, plus the class and passes F-19's second pass
/// needs (vu1.md "`skinned_fresnel` (program 9) and the rider shader classes"): <c>riderClass</c> (instance +4),
/// <c>prevClass</c> (the class of the batch drawn before the material's first batch, 0 for none: the base class
/// draws with the mem 53 it left), <c>base1</c> / <c>base2</c> (the passes' stored basecolor bytes, alpha halved),
/// <c>blend1</c> / <c>blend2</c> (the GS ALPHA words) and the second layer's texture: <c>secondSlot</c> (its binding
/// name, e.g. `__envmap__` or `fx_rider_skin_specular`) and <c>second</c> (the embedded image of a shared
/// `fx_rider_*` texture or a slot texture).
/// </summary>
public static class RiderGltf
{
    /// <param name="decode">Decodes the texture object at a slot offset to (width, height, RGBA).</param>
    /// <param name="shared">Decodes a shared texture by binding name (`texture/&lt;name&gt;.tex`), null when there is none.</param>
    public static void Export(RiderModel model, Func<int, (int Width, int Height, byte[] Rgba)> decode, string name, string path,
        Func<string, (int Width, int Height, byte[] Rgba)?>? shared = null)
    {
        var bin = new MemoryStream();
        var bufferViews = new JsonArray();
        var accessors = new JsonArray();

        int View(ReadOnlySpan<byte> data, int? target = null)
        {
            while (bin.Length % 4 != 0) bin.WriteByte(0);
            var view = new JsonObject { ["buffer"] = 0, ["byteOffset"] = bin.Length, ["byteLength"] = data.Length };
            if (target is { } t) view["target"] = t;
            bin.Write(data);
            bufferViews.Add(view);
            return bufferViews.Count - 1;
        }

        int Accessor<T>(T[] values, int componentType, string type, int? target, JsonArray? min = null, JsonArray? max = null) where T : struct
        {
            int count = values.Length * Marshal.SizeOf<T>() / (componentType == 5126 ? 4 : componentType == 5123 ? 2 : 1)
                        / type switch { "SCALAR" => 1, "VEC2" => 2, "VEC3" => 3, "VEC4" => 4, _ => 16 };
            var a = new JsonObject
            {
                ["bufferView"] = View(MemoryMarshal.AsBytes(values.AsSpan()), target), ["componentType"] = componentType,
                ["count"] = count, ["type"] = type,
            };
            if (min is not null) { a["min"] = min; a["max"] = max; }
            accessors.Add(a);
            return accessors.Count - 1;
        }

        // Skeleton: nodes 0..n-1 are the joints, node n the mesh.
        var nodes = new JsonArray();
        var bones = model.Bones;
        for (int i = 0; i < bones.Count; i++)
        {
            var b = bones[i];
            var node = new JsonObject { ["name"] = b.Name, ["translation"] = new JsonArray(b.Offset.X, b.Offset.Y, b.Offset.Z) };
            var children = bones.Where(c => c.Parent == i).Select(c => (JsonNode)c.Index).ToArray();
            if (children.Length > 0) node["children"] = new JsonArray(children);
            nodes.Add(node);
        }
        var inverseBind = new float[bones.Count * 16];
        for (int i = 0; i < bones.Count; i++)
        {
            var m = Matrix4x4.CreateTranslation(-bones[i].BindPosition);
            float[] cols = [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];
            cols.CopyTo(inverseBind, i * 16);
        }
        int ibm = Accessor(inverseBind, 5126, "MAT4", null);

        var images = new JsonArray();
        var textures = new JsonArray();
        var textureIndex = new Dictionary<int, int>();
        var sharedIndex = new Dictionary<string, int?>();
        int Image(int w, int h, byte[] rgba)
        {
            using var png = new MemoryStream();
            PngWriter.Write(png, w, h, rgba);
            images.Add(new JsonObject { ["bufferView"] = View(png.ToArray()), ["mimeType"] = "image/png" });
            textures.Add(new JsonObject { ["source"] = images.Count - 1, ["sampler"] = 0 });
            return textures.Count - 1;
        }
        static JsonArray Bytes(byte[] b) => new(b.Select(x => (JsonNode)(int)x).ToArray());
        var materials = new JsonArray();
        for (int i = 0; i < model.Shaders.Count; i++)
        {
            var reference = model.ShaderTextures[i];
            var mc3 = new JsonObject { ["shader"] = model.Shaders[i] };
            if (reference.Name is { } bound) mc3["texture"] = bound;
            var pbr = new JsonObject { ["metallicFactor"] = 0, ["roughnessFactor"] = 1 };
            if (reference.ObjectOffset is { } offset)
            {
                if (!textureIndex.TryGetValue(offset, out int ti))
                {
                    var (w, h, rgba) = decode(offset);
                    using var png = new MemoryStream();
                    PngWriter.Write(png, w, h, rgba);
                    images.Add(new JsonObject { ["bufferView"] = View(png.ToArray()), ["mimeType"] = "image/png" });
                    textures.Add(new JsonObject { ["source"] = images.Count - 1, ["sampler"] = 0 });
                    textureIndex[offset] = ti = textures.Count - 1;
                }
                pbr["baseColorTexture"] = new JsonObject { ["index"] = ti };
            }
            if (i < model.ShaderPasses.Count)
            {
                var sp = model.ShaderPasses[i];
                mc3["riderClass"] = sp.ClassId;
                int first = model.BatchShaders.ToList().IndexOf(i);
                mc3["prevClass"] = first > 0 && model.BatchShaders[first - 1] < model.ShaderPasses.Count ? model.ShaderPasses[model.BatchShaders[first - 1]].ClassId : 0;
                if (sp.FirstBase is { } b1) mc3["base1"] = Bytes(b1);
                if (sp.SecondBase is { } b2) mc3["base2"] = Bytes(b2);
                if (sp.FirstBlend is { } a1) mc3["blend1"] = a1;
                if (sp.SecondBlend is { } a2) mc3["blend2"] = a2;
                if (sp.SecondTexture is { } st)
                {
                    if (st.Name is { } sn) mc3["secondSlot"] = sn;
                    int? si = null;
                    // Runtime slots (`__envmap__`, `__specular__`) bind the renderer's maps, whatever their placeholder.
                    if (st.Name?.StartsWith("__", StringComparison.Ordinal) == true) { }
                    else if (st.ObjectOffset is { } so)
                    {
                        if (!textureIndex.TryGetValue(so, out int t)) { var (w, h, rgba) = decode(so); textureIndex[so] = t = Image(w, h, rgba); }
                        si = t;
                    }
                    else if (st.Name is { } n && shared is not null)
                    {
                        if (!sharedIndex.TryGetValue(n, out si)) sharedIndex[n] = si = shared(n) is { } img ? Image(img.Width, img.Height, img.Rgba) : null;
                    }
                    if (si is { } index) mc3["second"] = index;
                }
            }
            materials.Add(new JsonObject { ["name"] = model.Shaders[i], ["pbrMetallicRoughness"] = pbr, ["extras"] = new JsonObject { ["mc3"] = mc3 } });
        }

        var primitives = new JsonArray();
        for (int bi = 0; bi < model.Batches.Count; bi++)
        {
            var verts = model.Batches[bi].SelectMany(p => p.Vertices).ToArray();
            var indices = new List<ushort>();
            int baseIndex = 0;
            foreach (var packet in model.Batches[bi])
            {
                foreach (var (a, b, c) in packet.Triangles())
                    indices.AddRange([(ushort)(baseIndex + a), (ushort)(baseIndex + b), (ushort)(baseIndex + c)]);
                baseIndex += packet.Vertices.Length;
            }
            if (indices.Count == 0) continue;
            var pos = verts.Select(v => v.Position).ToArray();
            var lo = pos.Aggregate(Vector3.Min); var hi = pos.Aggregate(Vector3.Max);
            var joints = new byte[verts.Length * 4];
            var weights = new Vector4[verts.Length];
            for (int i = 0; i < verts.Length; i++)
            {
                var v = verts[i];
                joints[i * 4] = (byte)v.Bone0; joints[i * 4 + 1] = (byte)v.Bone1; joints[i * 4 + 2] = (byte)v.Bone2;
                weights[i] = new Vector4(v.Weight0, v.Weight1, v.Weight2, 0);
            }
            primitives.Add(new JsonObject
            {
                ["attributes"] = new JsonObject
                {
                    ["POSITION"] = Accessor(pos, 5126, "VEC3", 34962, new JsonArray(lo.X, lo.Y, lo.Z), new JsonArray(hi.X, hi.Y, hi.Z)),
                    ["NORMAL"] = Accessor(verts.Select(v => v.Normal).ToArray(), 5126, "VEC3", 34962),
                    ["TEXCOORD_0"] = Accessor(verts.Select(v => v.Uv).ToArray(), 5126, "VEC2", 34962),
                    ["JOINTS_0"] = Accessor(joints, 5121, "VEC4", 34962),
                    ["WEIGHTS_0"] = Accessor(weights, 5126, "VEC4", 34962),
                },
                ["indices"] = Accessor(indices.ToArray(), 5123, "SCALAR", 34963),
                ["material"] = model.BatchShaders[bi],
            });
        }
        nodes.Add(new JsonObject { ["name"] = name, ["mesh"] = 0, ["skin"] = 0 });

        var sphere = model.BoundingSphere;
        var root = new JsonObject
        {
            ["asset"] = new JsonObject { ["version"] = "2.0", ["generator"] = "MC3DE tooling" },
            ["scene"] = 0,
            ["scenes"] = new JsonArray(new JsonObject { ["nodes"] = new JsonArray(0, bones.Count) }),
            ["nodes"] = nodes,
            ["skins"] = new JsonArray(new JsonObject
            {
                ["inverseBindMatrices"] = ibm, ["skeleton"] = 0,
                ["joints"] = new JsonArray(Enumerable.Range(0, bones.Count).Select(i => (JsonNode)i).ToArray()),
            }),
            ["meshes"] = new JsonArray(new JsonObject { ["name"] = name, ["primitives"] = primitives }),
            ["materials"] = materials,
            ["samplers"] = new JsonArray(new JsonObject { ["magFilter"] = 9729, ["minFilter"] = 9729, ["wrapS"] = 10497, ["wrapT"] = 10497 }),
            ["buffers"] = new JsonArray(new JsonObject { ["byteLength"] = bin.Length }),
            ["bufferViews"] = bufferViews,
            ["accessors"] = accessors,
            ["extras"] = new JsonObject
            {
                ["mc3"] = new JsonObject
                {
                    ["sphere"] = new JsonArray(sphere.X, sphere.Y, sphere.Z, sphere.W),
                    // Bone mirror partners (−1 none), for mirrored animation channels.
                    ["mirror"] = new JsonArray(bones.Select(b => (JsonNode)b.Mirror).ToArray()),
                },
            },
        };
        if (images.Count > 0) { root["images"] = images; root["textures"] = textures; }
        WriteGlb(path, Encoding.UTF8.GetBytes(root.ToJsonString()), bin);
    }

    private static void WriteGlb(string path, byte[] json, MemoryStream bin)
    {
        int jsonLen = (json.Length + 3) & ~3, binLen = (int)((bin.Length + 3) & ~3);
        using var f = File.Create(path);
        var w = new byte[4];
        void U32(uint v) { BinaryPrimitives.WriteUInt32LittleEndian(w, v); f.Write(w); }
        U32(0x46546C67); U32(2); U32((uint)(12 + 8 + jsonLen + 8 + binLen));
        U32((uint)jsonLen); U32(0x4E4F534A);
        f.Write(json); for (int i = json.Length; i < jsonLen; i++) f.WriteByte(0x20);
        U32((uint)binLen); U32(0x004E4942);
        bin.Position = 0; bin.CopyTo(f); for (long i = bin.Length; i < binLen; i++) f.WriteByte(0);
    }
}

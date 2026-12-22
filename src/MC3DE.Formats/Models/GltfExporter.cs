using System.Buffers.Binary;
using System.Numerics;
using System.Text;
using System.Text.Json.Nodes;
using MC3DE.Formats.Imaging;

namespace MC3DE.Formats.Models;

/// <summary>
/// Writes a <see cref="Model"/> as binary glTF 2.0 (.glb) for the engine: one glTF mesh per unique mesh, one node
/// per part (instancing), PNG textures embedded. Vertex attributes: POSITION, NORMAL, COLOR_0 (float4, PS2 scale:
/// 1.0 = neutral, may exceed 1), TEXCOORD_0, TEXCOORD_1 (second UV set; equals TEXCOORD_0 when absent).
/// <para>Materials are unlit (KHR_materials_unlit). A two-layer material carries
/// <c>extras.mc3 = { kind: "window"|"detail", layerTexture, tint[4], layerScale[2] }</c>:
/// window = <c>base + layer(TEXCOORD_1) * tint * base.a</c>; detail = <c>base * (1 - layer(TEXCOORD_0 * scale).a)</c>.</para>
/// Nodes may have mirroring (negative determinant) transforms; per glTF, their winding is reversed.
/// City nodes carry <c>extras.mc3.pass</c> = opaque | decal | additive | blend (see <see cref="CityPass"/>).
/// </summary>
public static class GltfExporter
{
    public static void Export(Model model, ModelLoader loader, string path)
    {
        var bin = new MemoryStream();
        var bufferViews = new JsonArray();
        var accessors = new JsonArray();
        var images = new JsonArray();
        var textures = new JsonArray();
        var materials = new JsonArray();
        var meshes = new JsonArray();
        var nodes = new JsonArray();

        int View(ReadOnlySpan<byte> data, int? target = null)
        {
            while (bin.Length % 4 != 0) bin.WriteByte(0);
            var view = new JsonObject { ["buffer"] = 0, ["byteOffset"] = bin.Length, ["byteLength"] = data.Length };
            if (target is { } t) view["target"] = t;
            bin.Write(data);
            bufferViews.Add(view);
            return bufferViews.Count - 1;
        }

        int Accessor(int view, int componentType, int count, string type, JsonArray? min = null, JsonArray? max = null)
        {
            var a = new JsonObject { ["bufferView"] = view, ["componentType"] = componentType, ["count"] = count, ["type"] = type };
            if (min is not null) { a["min"] = min; a["max"] = max; }
            accessors.Add(a);
            return accessors.Count - 1;
        }

        int Floats<T>(T[] values, string type, bool bounds = false) where T : struct
        {
            var bytes = System.Runtime.InteropServices.MemoryMarshal.AsBytes(values.AsSpan());
            JsonArray? min = null, max = null;
            if (bounds && values is Vector3[] v3 && v3.Length > 0)
            {
                var lo = v3.Aggregate(Vector3.Min); var hi = v3.Aggregate(Vector3.Max);
                min = [lo.X, lo.Y, lo.Z]; max = [hi.X, hi.Y, hi.Z];
            }
            return Accessor(View(bytes, 34962), 5126, values.Length, type, min, max);
        }

        // Textures (deduplicated by key) and materials (one per distinct texture key, plus untextured).
        var textureIndex = new Dictionary<string, int>(StringComparer.OrdinalIgnoreCase);
        var textureOf = new Dictionary<MC3DE.Formats.Textures.Texture, int>(ReferenceEqualityComparer.Instance);
        var textureOfContent = new Dictionary<string, int>();
        string contentKey = "";
        int? TextureFor(string? key)
        {
            if (key is null) return null;
            if (textureIndex.TryGetValue(key, out var existing)) return existing;
            var tex = loader.LoadTexture(key);
            if (tex is null) return null;
            // Keys aliasing one texture object (per-template car keys, scrolling/tinted cards) share its image.
            if (textureOf.TryGetValue(tex, out var same)) return textureIndex[key] = same;
            // Distinct texture objects with the same pixels (city material variant tables carry their own copies)
            // share one image too.
            var rgba = tex.ToRgba();
            using (var sha = System.Security.Cryptography.SHA256.Create())
            {
                foreach (var level in tex.RgbaLevels ?? []) sha.TransformBlock(level, 0, level.Length, null, 0);
                if (tex.Thumbnail is { } th) sha.TransformBlock(th, 0, th.Length, null, 0);
                sha.TransformFinalBlock(rgba, 0, rgba.Length);
                string content = $"{tex.Width}x{tex.Height}:{Convert.ToHexString(sha.Hash!)}";
                if (textureOfContent.TryGetValue(content, out var twin)) return textureIndex[key] = textureOf[tex] = twin;
                contentKey = content;
            }
            using var png = new MemoryStream();
            PngWriter.Write(png, tex.Width, tex.Height, rgba);
            images.Add(new JsonObject { ["bufferView"] = View(png.ToArray()), ["mimeType"] = "image/png", ["name"] = key });
            var texture = new JsonObject { ["sampler"] = 0, ["source"] = images.Count - 1 };
            // The PS2's own lower mip levels (F-05), as further images listed in `extras.mc3.mips`.
            if (tex.RgbaLevels is { Count: > 0 } levels)
            {
                var mips = new JsonArray();
                for (int k = 0; k < levels.Count; k++)
                {
                    var (lw, lh) = tex.MipSize(k + 1);
                    if (levels[k].Length != lw * lh * 4) break;
                    using var lp = new MemoryStream();
                    PngWriter.Write(lp, lw, lh, levels[k]);
                    images.Add(new JsonObject { ["bufferView"] = View(lp.ToArray()), ["mimeType"] = "image/png", ["name"] = $"{key}#L{k + 1}" });
                    mips.Add(images.Count - 1);
                }
                texture["extras"] = new JsonObject { ["mc3"] = new JsonObject { ["mips"] = mips } };
            }
            // City textures: the 16 × 16 thumbnail drawn past the level count (GU-111), as `extras.mc3.thumb`.
            if (tex.Thumbnail is { Length: 16 * 16 * 4 } thumbRgba)
            {
                using var tp = new MemoryStream();
                PngWriter.Write(tp, 16, 16, thumbRgba);
                images.Add(new JsonObject { ["bufferView"] = View(tp.ToArray()), ["mimeType"] = "image/png", ["name"] = $"{key}#thumb" });
                if (texture["extras"]?["mc3"] is not JsonObject texMc3) texture["extras"] = new JsonObject { ["mc3"] = texMc3 = new JsonObject() };
                texMc3["thumb"] = images.Count - 1;
                texMc3["levelCount"] = tex.LevelCount;
            }
            textures.Add(texture);
            textureOfContent[contentKey] = textures.Count - 1;
            return textureIndex[key] = textureOf[tex] = textures.Count - 1;
        }

        var materialIndex = new Dictionary<string, int>(StringComparer.OrdinalIgnoreCase);
        int MaterialFor(string? key)
        {
            string k = key ?? "";
            if (materialIndex.TryGetValue(k, out var existing)) return existing;
            var pbr = new JsonObject { ["metallicFactor"] = 0.0, ["roughnessFactor"] = 1.0 };
            if (TextureFor(key) is { } t)
            {
                pbr["baseColorTexture"] = new JsonObject { ["index"] = t };
                // Material colour factor (PS2 units, 1 = 0x80): the class-2 hdr_object base colour.
                if (key is not null && model.Tints.TryGetValue(key, out var tint))
                    pbr["baseColorFactor"] = new JsonArray(tint.X, tint.Y, tint.Z, tint.W);
            }
            else pbr["baseColorFactor"] = new JsonArray(0.63, 0.63, 0.67, 1.0);
            var mat = new JsonObject
            {
                ["name"] = k.Length > 0 ? k : "untextured",
                ["pbrMetallicRoughness"] = pbr,
                ["extensions"] = new JsonObject { ["KHR_materials_unlit"] = new JsonObject() },
            };
            if (key is not null && model.Layers.TryGetValue(key, out var layer) && TextureFor(layer.LayerTexture) is { } lt)
                mat["extras"] = new JsonObject
                {
                    ["mc3"] = new JsonObject
                    {
                        ["kind"] = layer.Kind switch { CityShaderKind.Window => "window", CityShaderKind.Specular => "specular", CityShaderKind.GarageLightmap => "garageLightmap", CityShaderKind.GarageCar => "garageCar", _ => "detail" },
                        ["layerTexture"] = lt,
                        ["tint"] = new JsonArray(layer.Tint.X, layer.Tint.Y, layer.Tint.Z, layer.Tint.W),
                        ["layerScale"] = new JsonArray(layer.LayerScale.X, layer.LayerScale.Y),
                    },
                };
            // City water (water.shadert passes 2 / 3, drawn by the engine in one fragment).
            if (key is not null && model.WaterMaterials.Contains(key))
                mat["extras"] = new JsonObject { ["mc3"] = new JsonObject { ["kind"] = "water" } };
            // Light cards: scroll uv0 by (frac(u*t), frac(v*t)) with t the game clock in seconds (CityMaterials.CardScroll).
            // `billboard`: it turns to the camera (CityShaderKind.Card).
            bool billboard = key is not null && model.Billboards.Contains(key);
            if (key is not null && (model.UvScroll.TryGetValue(key, out var uv) || billboard))
            {
                var card = new JsonObject { ["kind"] = "card", ["uvScroll"] = new JsonArray(uv.X, uv.Y) };
                if (billboard) card["billboard"] = true;
                mat["extras"] = new JsonObject { ["mc3"] = card };
            }
            // Animated signs: texture (int)(frameRate * t) % count.
            if (key is not null && model.TextureFrames.TryGetValue(key, out var anim))
                mat["extras"] = new JsonObject
                {
                    ["mc3"] = new JsonObject { ["kind"] = "frames", ["frameRate"] = anim.Rate, ["frames"] = new JsonArray(anim.Keys.Select(k => (JsonNode)TextureFor(k)!.Value).ToArray()) },
                };
            // Car parts drawn by VU program 15: lit by the car's light rig instead of a vertex colour.
            if (key is not null && model.RigLit.TryGetValue(key, out var lit))
                mat["extras"] = new JsonObject { ["mc3"] = new JsonObject { ["kind"] = "rig", ["litScale"] = new JsonArray(lit.X, lit.Y, lit.Z, lit.W), ["morph"] = model.Morph.Contains(key), ["opaque"] = model.Opaque.Contains(key) } };
            // VU program 1's lit branch also takes the vertex colour (/ 255; Model.VertexColour).
            if (key is not null && model.VertexColour.Contains(key) && mat["extras"]?["mc3"] is JsonObject cpvMc3)
                cpvMc3["cpv"] = true;
            // A template binding only runtime slots (the per-car plate `__licenseplate__`, the logos `__logo__`, …;
            // GU-12): the engine binds the car's own image there in place of the preview colour (mc3_assets::plate).
            if (key is not null && model.Slots.TryGetValue(key, out var slots))
            {
                if (mat["extras"]?["mc3"] is not JsonObject slotMc3) mat["extras"] = new JsonObject { ["mc3"] = slotMc3 = new JsonObject { ["kind"] = "slot" } };
                slotMc3["slot"] = slots[0];
                // aa_trim / carpaint_novinyl: the paint map through `texgen reflect` (CarDefinition.MetalflakeTexgen).
                if (model.Texgen.TryGetValue(key, out var tg)) slotMc3["texgen"] = new JsonArray(tg.X, tg.Y, tg.Z, tg.W);
                // carpaint_novinyl's pass 2: the environment map by a Fresnel alpha (Model.PaintFresnel).
                if (model.PaintFresnel.Contains(key)) slotMc3["paintFresnel"] = true;
            }
            // A texgen without a runtime slot (the pumpkin head's `chrome` binding `none`): its class's ambient lift.
            if (key is not null && !model.Slots.ContainsKey(key) && model.Texgen.TryGetValue(key, out var otg) && mat["extras"]?["mc3"] is JsonObject otgMc3)
                otgMc3["texgen"] = new JsonArray(otg.X, otg.Y, otg.Z, otg.W);
            // `car_window`'s second pass: the environment map through program 10's texgen (CarDefinition.ReadWindowFresnel).
            if (key is not null && model.WindowFresnel.TryGetValue(key, out var wf) && mat["extras"]?["mc3"] is JsonObject wfMc3)
                wfMc3["fresnel"] = new JsonArray(wf.X, wf.Y, wf.Z, wf.W);
            // Carbon fibre's passes 2 and 3 over its texture at pass 1's UV scale (CarDefinition.CarbonUvScale).
            if (key is not null && model.Carbon.TryGetValue(key, out var cuv) && mat["extras"]?["mc3"] is JsonObject cfMc3)
                cfMc3["carbon"] = new JsonArray(cuv.X, cuv.Y);
            // masked_chrome's pass 2: the environment map over texture %0's alpha (CarDefinition.SecondLayerTextures).
            if (key is not null && model.MaskedChrome.TryGetValue(key, out var mk) && mat["extras"]?["mc3"] is JsonObject mkMc3)
            {
                mkMc3["masked"] = new JsonArray(mk.X, mk.Y, mk.Z, mk.W);
                if (model.MaskedSpecular.Contains(key)) mkMc3["maskedMap"] = "__specular__";
                // `sprocket`: pass 2 rig-lit (program 6) though not rim chrome (Model.MaskedLit).
                if (model.MaskedLit.Contains(key)) mkMc3["maskedLit"] = true;
                // `tex_overlay_chrome_wheel_hi_lod`: the texture laid over the chrome (Model.RimOverlay).
                if (model.RimOverlay.Contains(key)) mkMc3["rimOverlay"] = true;
            }
            // `default_shiny_rim(_no_alpha)`: the map through program 11's texgen over the lit texture (Model.ShinyRim).
            if (key is not null && model.ShinyRim.TryGetValue(key, out var shiny) && mat["extras"]?["mc3"] is JsonObject shMc3)
            {
                shMc3["shiny"] = shiny.NoAlpha ? "blend" : "add";
                shMc3["shinyMap"] = shiny.Specular ? "__specular__" : "__envmap__";
                if (model.ShinyTexture.TryGetValue(key, out var stKey) && TextureFor(stKey) is { } stIndex) shMc3["shinyTexture"] = stIndex;
            }
            // colored_glass's pass 2: the map by a Fresnel alpha (Model.GlassMap, GU-172).
            if (key is not null && model.GlassMap.Contains(key) && mat["extras"]?["mc3"] is JsonObject glMc3)
                glMc3["glassMap"] = true;
            // The emissive lights' program 10 pass 2: the map by a Fresnel alpha (Model.Emissive, GU-172).
            if (key is not null && model.Emissive.Contains(key) && mat["extras"]?["mc3"] is JsonObject emMc3)
                emMc3["emissive"] = true;
            // The light levels the material's class setup reads each frame (Model.Lights, GU-172).
            if (key is not null && model.Lights.TryGetValue(key, out var light) && mat["extras"]?["mc3"] is JsonObject ltMc3)
                ltMc3["light"] = light;
            // `rubber`'s pass 2: the map laid over by a Fresnel alpha (Model.Rubber, GU-172).
            if (key is not null && model.Rubber.TryGetValue(key, out var rubberSpecular) && mat["extras"]?["mc3"] is JsonObject rbMc3)
                rbMc3["rubber"] = rubberSpecular ? "__specular__" : "__envmap__";
            // The tyres' pass 2: `__specular__` added by the texel alpha (Model.Tyre).
            if (key is not null && model.Tyre.Contains(key) && mat["extras"]?["mc3"] is JsonObject tyMc3)
                tyMc3["tyre"] = true;
            // The brakes' shader classes, and the caliper's second pass texture (Model.Brakes).
            if (key is not null && model.Brakes.TryGetValue(key, out var brake) && mat["extras"]?["mc3"] is JsonObject brMc3)
            {
                brMc3["brake"] = brake;
                if (brake == "caliper" && TextureFor(Model.CaliperDot) is { } dot) brMc3["dot"] = dot;
            }
            // The rims' chrome: the engine puts the car's `RimChromecolor` in for the class defaults (Model.RimChrome).
            if (key is not null && model.RimChrome.Contains(key) && mat["extras"]?["mc3"] is JsonObject rimMc3)
                rimMc3["rim"] = true;
            // GU-127: a rim instance's own colour, drawn in place of the car's.
            if (key is not null && model.RimOwnColour.TryGetValue(key, out var roc) && mat["extras"]?["mc3"] is JsonObject rocMc3)
                rocMc3["rimColour"] = new JsonArray(roc.X, roc.Y, roc.Z, roc.W);
            // The rims' inserts: the engine puts the car's `RimInsertColor` in for the class defaults (Model.RimInsert).
            if (key is not null && model.RimInsert.Contains(key) && mat["extras"]?["mc3"] is JsonObject insMc3)
                insMc3["rimInsert"] = true;
            // `ambient_body` (shader class 0x2E): the engine sets the base colour per instance (the traffic paint).
            if (key is not null && model.BaseColor.Contains(key))
                mat["extras"] = new JsonObject { ["mc3"] = new JsonObject { ["kind"] = "basecolor" } };
            // GU-125: a `.type` pass of VU program 15, which reads no vertex colour; its mem 42 before the instance colour.
            if (key is not null && model.Program15.TryGetValue(key, out var vu15))
            {
                if (mat["extras"]?["mc3"] is not JsonObject vuMc3) mat["extras"] = new JsonObject { ["mc3"] = vuMc3 = new JsonObject() };
                vuMc3["vu15"] = new JsonArray(vu15.X, vu15.Y, vu15.Z, vu15.W);
                // GU-125: drawn before the body, at mem 42 alpha 0 on the first car the traffic draw draws.
                if (model.PreBody.Contains(key)) vuMc3["preBody"] = true;
            }
            // Car paint (carpaint.shadert): the engine lays the car's vinyl (`__decal__`, pass 2) over it.
            if (key == "colour:carpaint")
                mat["extras"] = new JsonObject { ["mc3"] = new JsonObject { ["kind"] = "carpaint" } };
            // Cars: the shader instances' first-pass render states as [id, value] pairs (R-08).
            if (key is not null && model.MaterialStates.TryGetValue(key, out var mst))
            {
                if (mat["extras"]?["mc3"] is not JsonObject stMc3) mat["extras"] = new JsonObject { ["mc3"] = stMc3 = new JsonObject() };
                stMc3["states"] = new JsonArray(mst.OrderBy(e => e.Key).Select(e => (JsonNode)new JsonArray(e.Key, (uint)e.Value)).ToArray());
            }
            // Cars: the model draw sweep that draws the material (its shader's draw bucket, R-08).
            if (key is not null && model.MaterialSweeps.TryGetValue(key, out int sweep))
            {
                if (mat["extras"]?["mc3"] is not JsonObject swMc3) mat["extras"] = new JsonObject { ["mc3"] = swMc3 = new JsonObject() };
                swMc3["sweep"] = sweep;
            }
            materials.Add(mat);
            return materialIndex[k] = materials.Count - 1;
        }

        // Meshes: unique by (mesh instance, its material texture list).
        var meshIndex = new Dictionary<(Mesh, string), int>();
        // Vertex and index accessors are per vertex list and triangle array, shared by every glTF mesh drawing them with
        // another texture list (city material variants, CityMaterials) and, the colours apart, by a city mesh's light
        // sets (Mesh.Geometry).
        var attributeCache = new Dictionary<IReadOnlyList<MeshVertex>, JsonObject>(ReferenceEqualityComparer.Instance);
        var indexCache = new Dictionary<int[], int>(ReferenceEqualityComparer.Instance);
        JsonObject Attributes(IReadOnlyList<MeshVertex> vertices, IReadOnlyList<MeshVertex>? geometry)
        {
            if (attributeCache.TryGetValue(vertices, out var attributes)) return attributes;
            if (geometry is not null)
            {
                attributes = (JsonObject)Attributes(geometry, null).DeepClone();
                attributes["COLOR_0"] = Floats(vertices.Select(v => v.Colour).ToArray(), "VEC4");
                return attributeCache[vertices] = attributes;
            }
            attributes = new JsonObject
            {
                ["POSITION"] = Floats(vertices.Select(v => v.Position).ToArray(), "VEC3", bounds: true),
                ["NORMAL"] = Floats(vertices.Select(v => SafeNormal(v.Normal)).ToArray(), "VEC3"),
                ["COLOR_0"] = Floats(vertices.Select(v => v.Colour).ToArray(), "VEC4"),
                ["TEXCOORD_0"] = Floats(vertices.Select(v => v.Uv).ToArray(), "VEC2"),
                ["TEXCOORD_1"] = Floats(vertices.Select(v => v.Uv2 == default ? v.Uv : v.Uv2).ToArray(), "VEC2"),
            };
            // The car morph data (V4-8 at +128: dent vector bytes and the zone byte), damage.md "Deformation".
            if (vertices.Any(v => v.Dent != default))
                attributes["_DENT"] = Floats(vertices.Select(v => v.Dent).ToArray(), "VEC4");
            return attributeCache[vertices] = attributes;
        }
        foreach (var part in model.Parts)
        {
            var key = (part.Mesh, string.Join("|", part.MaterialTextures));
            if (!meshIndex.TryGetValue(key, out int mi))
            {
                var m = part.Mesh;
                var attributes = Attributes(m.Vertices, m.Geometry);
                var primitives = new JsonArray();
                for (int k = 0; k < m.Materials.Count; k++)
                {
                    var tris = m.Materials[k].Triangles;
                    if (tris.Length == 0) continue;
                    if (!indexCache.TryGetValue(tris, out int indices))
                    {
                        var idx = new byte[tris.Length * 4];
                        for (int i = 0; i < tris.Length; i++) BinaryPrimitives.WriteInt32LittleEndian(idx.AsSpan(i * 4), tris[i]);
                        indices = indexCache[tris] = Accessor(View(idx, 34963), 5125, tris.Length, "SCALAR");
                    }
                    primitives.Add(new JsonObject
                    {
                        ["attributes"] = attributes.DeepClone(),
                        ["indices"] = indices,
                        ["material"] = MaterialFor(k < part.MaterialTextures.Count ? part.MaterialTextures[k] : null),
                    });
                }
                if (primitives.Count == 0) continue;
                meshes.Add(new JsonObject { ["name"] = part.MeshPath, ["primitives"] = primitives });
                mi = meshIndex[key] = meshes.Count - 1;
            }
            var t = part.Transform;
            var node = new JsonObject { ["mesh"] = mi, ["name"] = part.MeshPath };
            if (part.Pass is { } pass)
                node["extras"] = new JsonObject { ["mc3"] = new JsonObject { ["pass"] = pass.ToString().ToLowerInvariant() } };
            if (part.Lod is int lod)
                node["extras"] = new JsonObject { ["mc3"] = new JsonObject { ["lod"] = lod } };
            if (part.Slots is { Count: > 0 } slots)
            {
                // `.carcfg` key and part index per slot table node on the part's path (customisation.md "Body parts").
                if (node["extras"]?["mc3"] is not JsonObject nodeMc3) node["extras"] = new JsonObject { ["mc3"] = nodeMc3 = new JsonObject() };
                nodeMc3["parts"] = new JsonArray(slots.Select(s => (JsonNode)new JsonArray(s.Key, s.Index)).ToArray());
            }
            if (part.Sphere is { } sphere)
            {
                // The game's draw bounding sphere (world centre, radius) for the city-texture thumbnail switch (GU-111).
                if (node["extras"]?["mc3"] is not JsonObject sphereMc3) node["extras"] = new JsonObject { ["mc3"] = sphereMc3 = new JsonObject() };
                sphereMc3["sphere"] = new JsonArray(sphere.X, sphere.Y, sphere.Z, sphere.W);
            }
            if (part.States is { Count: > 0 } states)
            {
                // `.type` materials: the template's first-pass render states as [id, value] pairs (TemplateStates.States).
                if (node["extras"]?["mc3"] is not JsonObject statesMc3) node["extras"] = new JsonObject { ["mc3"] = statesMc3 = new JsonObject() };
                statesMc3["states"] = new JsonArray(states.Select(e => (JsonNode)new JsonArray(e.Key, e.Value)).ToArray());
            }
            if (part.Pvs is { } pvs)
            {
                // The part's object in the city's potentially-visible set (kind 0 instance / 1 placement, index; R-06).
                if (node["extras"]?["mc3"] is not JsonObject pvsMc3) node["extras"] = new JsonObject { ["mc3"] = pvsMc3 = new JsonObject() };
                pvsMc3["pvs"] = new JsonArray(pvs.Kind, pvs.Index);
                // The mesh the car environment map draws for the object (city.md "Visibility").
                if (part.Reflected) pvsMc3["reflected"] = true;
            }
            if (part.Rim != 0)
            {
                // Cars: the level-1 rim's spin-blur look (1..3, GU-112); the engine draws one look per wheel.
                if (node["extras"]?["mc3"] is not JsonObject rimMc3) node["extras"] = new JsonObject { ["mc3"] = rimMc3 = new JsonObject() };
                rimMc3["rimLook"] = part.Rim;
            }
            if (part.Bone is int bone)
            {
                // Cars: the skeleton bone the part is drawn with (R-19; `extras.mc3.skeleton`).
                if (node["extras"]?["mc3"] is not JsonObject boneMc3) node["extras"] = new JsonObject { ["mc3"] = boneMc3 = new JsonObject() };
                boneMc3["bone"] = bone;
            }
            if (!t.IsIdentity)
                node["matrix"] = new JsonArray(t.M11, t.M12, t.M13, t.M14, t.M21, t.M22, t.M23, t.M24,
                                               t.M31, t.M32, t.M33, t.M34, t.M41, t.M42, t.M43, t.M44);
            nodes.Add(node);
        }

        var root = new JsonObject
        {
            ["asset"] = new JsonObject { ["version"] = "2.0", ["generator"] = "MC3DE tooling" },
            ["extensionsUsed"] = new JsonArray("KHR_materials_unlit"),
            ["scene"] = 0,
            ["scenes"] = new JsonArray(new JsonObject { ["nodes"] = new JsonArray(Enumerable.Range(0, nodes.Count).Select(i => (JsonNode)i).ToArray()) }),
            ["nodes"] = nodes,
            ["meshes"] = meshes,
            ["materials"] = materials,
            ["samplers"] = new JsonArray(new JsonObject { ["magFilter"] = 9729, ["minFilter"] = 9729, ["wrapS"] = 10497, ["wrapT"] = 10497 }),
            ["buffers"] = new JsonArray(new JsonObject { ["byteLength"] = bin.Length }),
            ["bufferViews"] = bufferViews,
            ["accessors"] = accessors,
            ["extras"] = new JsonObject { ["source"] = model.TypePath, ["warnings"] = new JsonArray(model.Warnings.Select(w => (JsonNode)w).ToArray()) },
        };
        if (model.SpawnShift is not null || model.Exhausts is { Count: > 0 } || model.CameraVolumes is { Count: > 0 })
        {
            var mc3 = new JsonObject();
            if (model.SpawnShift is float shift) mc3["spawnShift"] = shift;
            if (model.DropShadow is { } ds) mc3["dropShadow"] = new JsonArray(ds.Select(v => (JsonNode)v).ToArray());
            if (model.DrivingRumble is { } r) mc3["drivingRumble"] = new JsonArray(r.Select(v => (JsonNode)v).ToArray());
            if (model.ImpactShake is { } js) mc3["impactShake"] = new JsonArray(js.Select(v => (JsonNode)v).ToArray());
            if (model.EmptyParts is { Count: > 0 } ep)
                mc3["emptyParts"] = new JsonArray(ep.Select(q => (JsonNode)new JsonArray(q.Key, q.Index, q.Node)).ToArray());
            if (model.LodRule is { } lr) mc3["lodRule"] = new JsonArray(lr.Select(v => (JsonNode)v).ToArray());
            // Exhaust outlets: tag → rows x, y, z then position (12 floats, car space).
            if (model.Exhausts is { Count: > 0 } ex)
            {
                var o = new JsonObject();
                foreach (var (name, m) in ex.OrderBy(e => e.Key, StringComparer.Ordinal))
                    o[name] = new JsonArray(new[] { m.M11, m.M12, m.M13, m.M21, m.M22, m.M23, m.M31, m.M32, m.M33, m.M41, m.M42, m.M43 }.Select(v => (JsonNode)v).ToArray());
                mc3["exhaust"] = o;
            }
            if (model.ExhaustRule is { } rule) mc3["exhaustRule"] = new JsonArray(rule.Select(v => (JsonNode)v).ToArray());
            // Camera volumes (R-27): [kind, n.x, n.y, n.z, d, …] each; the pop-up headlight index bound to kind 12.
            if (model.CameraVolumes is { Count: > 0 } cv)
                mc3["cameraVolumes"] = new JsonArray(cv.Select(v => (JsonNode)new JsonArray(v.Planes.Select(f => (JsonNode)f).Prepend(v.Kind).ToArray())).ToArray());
            if (model.PopupBound is int pb) mc3["popupBound"] = pb;
            // The wheels kinds 18..21 gate (left front / rear, right front / rear bone positions; null when missing).
            if (model.CameraVolumes is { Count: > 0 } && model.VolumeWheels is { } vw)
                mc3["volumeWheels"] = new JsonArray(vw.Select(w => w is { } p ? (JsonNode)new JsonArray(p.X, p.Y, p.Z) : null).ToArray());
            // The skeleton: [parent, rows x, y, z, position] per bone (R-19); the bone writers' tables; each outlet's bone.
            if (model.Skeleton is { Count: > 0 } sk)
                mc3["skeleton"] = new JsonArray(sk.Select(b => (JsonNode)new JsonArray(Rows(b.Local).Prepend(b.Parent).ToArray())).ToArray());
            if (model.BoneRig is { } rig) mc3["boneRig"] = BoneRig(rig);
            if (model.ExhaustBones is { Count: > 0 } eb)
            {
                var o = new JsonObject();
                foreach (var (name, bone) in eb.OrderBy(e => e.Key, StringComparer.Ordinal)) o[name] = bone;
                mc3["exhaustBones"] = o;
            }
            ((JsonObject)root["extras"]!)["mc3"] = mc3;
        }
        if (model.CityBounds is { } b)
            ((JsonObject)root["extras"]!)["mc3"] = new JsonObject { ["cityBounds"] = new JsonArray(b.Select(v => (JsonNode)v).ToArray()) };
        if (images.Count > 0) { root["images"] = images; root["textures"] = textures; }
        WriteGlb(path, Encoding.UTF8.GetBytes(root.ToJsonString()), bin);
    }

    private static JsonNode[] Rows(Matrix4x4 m) =>
        new[] { m.M11, m.M12, m.M13, m.M21, m.M22, m.M23, m.M31, m.M32, m.M33, m.M41, m.M42, m.M43 }.Select(v => (JsonNode)v).ToArray();

    private static JsonArray Floats(IEnumerable<float> v) => new(v.Select(f => (JsonNode)f).ToArray());
    private static JsonArray Ints(IEnumerable<int> v) => new(v.Select(f => (JsonNode)f).ToArray());

    /// <summary>`extras.mc3.boneRig` (CarDefinition.ReadBoneRig; car-definition.md "Other bone writers").</summary>
    private static JsonObject BoneRig(CarBoneRig rig) => new()
    {
        ["tips"] = new JsonArray(rig.Tips.Select(t => (JsonNode)new JsonArray(t.Bumper, t.Outlet, t.Bone, Floats(t.Position), Floats(t.Lo), Floats(t.Hi))).ToArray()),
        ["blowers"] = Ints(rig.Blowers),
        ["valves"] = Ints(rig.Valves),
        ["valveRest"] = new JsonArray(rig.ValveRest.Select(m => (JsonNode)Floats(m)).ToArray()),
        ["trunk"] = rig.Trunk,
        ["popups"] = Ints(rig.Popups),
        ["popupAngle"] = rig.PopupAngle,
        ["aero"] = new JsonArray(rig.Aero.Select(a => (JsonNode)new JsonArray(a.Index, a.Bone, Floats(a.Turn), Floats(a.Position), Floats(a.Matrix))).ToArray()),
        ["sideExhausts"] = Ints(rig.SideExhausts),
        ["halfRaise"] = rig.HalfRaise,
        ["neonShadow"] = rig.NeonShadow,
        ["fork"] = rig.Fork,
        ["handlebars"] = rig.Handlebars,
        ["wheelParts"] = new JsonArray(rig.WheelParts.Select(w => (JsonNode)new JsonArray(w.Record, w.Bone)).ToArray()),
    };

    private static Vector3 SafeNormal(Vector3 n) => float.IsFinite(n.X) && n.LengthSquared() > 1e-8f ? Vector3.Normalize(n) : Vector3.UnitY;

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

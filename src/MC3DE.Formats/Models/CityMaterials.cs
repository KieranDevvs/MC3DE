using System.Buffers.Binary;
using System.Numerics;
using MC3DE.Formats.Textures;

namespace MC3DE.Formats.Models;

/// <summary>
/// City material resolution (see docs/formats/city.md):
/// <code>
/// city header +0x08 u32 tableCount (18), +0x0C ptr tables
/// table (tag 0x007A1FB8): { tag, ptr entries, u16 count (one per material ID), u16 capacity }
/// entries[materialId] -> shader object for that table's pass, or null
/// mesh header +0x0C -> u16 material IDs (one per mesh material)
/// </code>
/// The 18 tables are material variants: each instance / placement record picks one with its byte +10 (the draws
/// FUN_0024C330 / FUN_00256FB8 pass root +0x0C + byte × 0x10 to FUN_002A9A38, which reads the entry with no
/// fallback); they differ in 250..520 of Atlanta's 1,329 entries. Root +0x10 is a 19th table, the sky hat's
/// (FUN_0025C1E8), appended here as <see cref="SkyTable"/>. See <see cref="Shader(int, int)"/> for the per-tag layouts.
/// </summary>
public enum CityShaderKind { Simple, Window, Detail, Card, Water, Specular, GarageLightmap, GarageCar }

/// <summary>A parsed city shader: base texture, optional layer texture, layer tint (0..1) and layer UV scale.</summary>
public sealed record CityShader(CityShaderKind Kind, int BaseTexture, int LayerTexture, Vector4 Tint, Vector2 LayerScale)
{
    /// <summary>Card UV scroll speed (texture widths / heights per second); see <see cref="CityMaterials.CardScroll"/>.</summary>
    public Vector2 UvScroll { get; init; }
    /// <summary>city_texanimation: the texture objects in order (else empty) and the frames per second.</summary>
    public IReadOnlyList<int> Frames { get; init; } = [];
    public float FrameRate { get; init; }
    /// <summary>Class-2 shaders (tag 0x7A1FC8): the template index (flags &gt;&gt; 15) &amp; 0x7F, else -1.</summary>
    public int Template { get; init; } = -1;
    /// <summary>Why the card's UV waveforms could not be reduced to a constant scroll, or null.</summary>
    public string? UvScrollProblem { get; init; }
}

public sealed class CityMaterials
{
    public const uint TableTag = 0x007A1FB8;
    public const uint BindingTag = 0x007A20E0;

    private readonly byte[] _data;
    private readonly uint _base;
    private readonly uint _delta; // packer type-tag offset of this file (CityTags.Delta)
    private readonly List<(int Entries, int Count)> _tables = [];

    public CityMaterials(byte[] data)
    {
        _data = data;
        _base = U32(0) - 0x80;
        _delta = CityTags.Delta(data);
        int count = (int)U32(0x88);
        if (count is < 1 or > 64 || !Valid(U32(0x8C))) return;
        int first = Reb(U32(0x8C));
        for (int t = 0; t < count; t++)
        {
            int h = first + 16 * t;
            if (h + 12 > data.Length || U32(h) != TableTag + _delta || !Valid(U32(h + 4))) break;
            _tables.Add((Reb(U32(h + 4)), BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(h + 8))));
        }
        if (_tables.Count == count && Valid(U32(0x90)) && U32(Reb(U32(0x90))) == TableTag + _delta && Valid(U32(Reb(U32(0x90)) + 4)))
        {
            int sky = Reb(U32(0x90));
            SkyTable = _tables.Count;
            _tables.Add((Reb(U32(sky + 4)), BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(sky + 8))));
        }
    }

    /// <summary>Index of the sky hat's material table (city root +0x10), or -1.</summary>
    public int SkyTable { get; } = -1;

    /// <summary>A single material table at <paramref name="tableHeader"/> (prop packs: the prop type's +0xB8; prop
    /// libraries: root +0x0C). The table's own tag gives the packer's tag offset (0, or Tokyo's 0x488).</summary>
    public CityMaterials(byte[] data, int tableHeader)
    {
        _data = data;
        _base = U32(0) - 0x80;
        _delta = 0;
        if (tableHeader < 0x80 || tableHeader + 12 > data.Length) return;
        _delta = U32(tableHeader) - TableTag;
        if (_delta is not (0 or 0x488) || !Valid(U32(tableHeader + 4))) { _delta = 0; return; }
        _tables.Add((Reb(U32(tableHeader + 4)), BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(tableHeader + 8))));
    }

    public int TableCount => _tables.Count;

    /// <summary>The packer's type-tag offset in use (0, or Tokyo's 0x488).</summary>
    public uint TagDelta => _delta;

    /// <summary>The material IDs of a city mesh (u16 array at the mesh header's +0x0C).</summary>
    public IReadOnlyList<int> MaterialIds(int meshHeader)
    {
        int count = BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(meshHeader + 8));
        if (!Valid(U32(meshHeader + 0x0C))) return [];
        int table = Reb(U32(meshHeader + 0x0C));
        var ids = new int[count];
        for (int k = 0; k < count; k++) ids[k] = BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(table + 2 * k));
        return ids;
    }

    public const uint SimpleTag = 0x007A1EF8;   // { tag, 0, tex }
    public const uint TintTag = 0x007A1FC8;     // { tag, flags, tex, [rgba floats, tex2] }
    public const uint WindowTag = 0x007B2318;   // { tag, flags, base, layer, rgba floats }: windows (base alpha) show the layer
    public const uint DetailTag = 0x007B22B8;   // { tag, flags, base, detail, su, sv }: alpha-only detail tiled su x sv
    /// <summary>Light cards, smoke columns, fire (shader 0x007B2258): { tag, flags, +0x08 → a 16-byte header plus an
    /// embedded tint shader (not the visible texture), +0x10 → a texture slot record whose +0 is the texture, …,
    /// +0x1C → the texture-matrix waveforms (<see cref="CardScroll"/>) }. The +0x10 slot's texture is the card's
    /// gradient (e.g. the light cone of s_prop_light_card_01x); the +0x08 tint is runtime-dependent (GU-31).</summary>
    public const uint CardTag = 0x007B2258;
    /// <summary>Class 0x14 `city_texanimation` (vtable 0x635B10): +0x0C rate (f32), +0x10 count (u8), +0x14 → the textures;
    /// the bind FUN_00597958 takes texture (int)(rate · clock) % count.</summary>
    public const uint TexAnimTag = 0x007B21F8;
    /// <summary>Named shaders (class 1: water.shader, road_reflector.shader, sign arrows): texture in the +0x10 slot.</summary>
    public const uint NamedTag = 0x007A1F58;
    /// <summary>`garage_car_chrome`'s class: a named shader whose one texture draws through its texgen (GU-182).</summary>
    public const uint ChromeTag = 0x007B2198;

    /// <summary>
    /// The material's shader, parsed by type tag from the first table that has an entry for it. Shader objects are
    /// small and packed back to back, so fields are read per tag rather than scanned.
    /// </summary>
    public CityShader? Shader(int materialId)
    {
        foreach (var (entries, count) in _tables)
            if (ShaderIn(entries, count, materialId) is { } found) return found;
        return null;
    }

    /// <summary>The material's shader in one table (a record's variant, or <see cref="SkyTable"/>), as the game reads
    /// it; an out-of-range table falls back to <see cref="Shader(int)"/>.</summary>
    public CityShader? Shader(int materialId, int table) =>
        table >= 0 && table < _tables.Count ? ShaderIn(_tables[table].Entries, _tables[table].Count, materialId) : Shader(materialId);

    /// <summary>File offset of the shader object a table holds for the material, or -1 (a variant that shares table 0's
    /// object has the same offset).</summary>
    public int ShaderObject(int materialId, int table)
    {
        if (table < 0 || table >= _tables.Count || materialId >= _tables[table].Count) return -1;
        uint p = U32(_tables[table].Entries + 4 * materialId);
        return Valid(p) ? Reb(p) : -1;
    }

    private CityShader? ShaderIn(int entries, int count, int materialId)
    {
        if (materialId >= count) return null;
        uint p = U32(entries + 4 * materialId);
        if (!Valid(p)) return null;
        int o = Reb(p);
        uint tag = U32(o) - _delta;
        int baseTex = Tex(o + 8);
        // Card (0x7B2258) and named (0x7A1F58: water, road reflector, sign arrows) shaders keep the texture in the
        // +0x10 slot record (+0).
        if ((tag is CardTag or NamedTag or ChromeTag) && baseTex < 0 && Valid(U32(o + 0x10))) baseTex = Tex(Reb(U32(o + 0x10)));
        if (tag == TexAnimTag && Valid(U32(o + 0x14)))
        {
            int list = Reb(U32(o + 0x14));
            var frames = Enumerable.Range(0, _data[o + 0x10]).Select(k => Tex(list + 4 * k)).ToList();
            if (frames.Count > 0 && frames.All(f => f != -1))
                return new CityShader(CityShaderKind.Simple, frames[0], -1, Vector4.One, Vector2.One) { Frames = frames, FrameRate = F(o + 0x0C) };
        }
        if (baseTex == -1) return null;
        return tag switch
        {
            WindowTag => new CityShader(CityShaderKind.Window, baseTex, Tex(o + 12), Rgba(o + 0x10), Vector2.One),
            DetailTag => new CityShader(CityShaderKind.Detail, baseTex, Tex(o + 12), Vector4.One, new Vector2(F(o + 0x10), F(o + 0x14))),
            CardTag => new CityShader(CityShaderKind.Card, baseTex, -1, StateBaseColor(U32(o + 8)) ?? Vector4.One, Vector2.One) { UvScroll = CardScroll(o).Scroll, UvScrollProblem = CardScroll(o).Problem },
            TintTag => new CityShader(CityShaderKind.Simple, baseTex, -1, TemplateTint(o), Vector2.One) { Template = (int)(U32(o + 4) >> 15) & 0x7F },
            // Both garage templates overwrite then apply blendset lightmap from UV1.
            // Only reflectingground preserves the base texture alpha for phase 4.
            NamedTag when TemplateName(o) is "garage_lightmap_subtract.shadert" or "garage_lightmap_subtract_reflectingground.shadert" =>
                new CityShader(CityShaderKind.GarageLightmap, baseTex, SecondPassTexture(o),
                    new Vector4(1, 1, 1, TemplateName(o) == "garage_lightmap_subtract.shadert" ? 0 : 1), Vector2.One),
            NamedTag or ChromeTag when TemplateName(o) is { } car && car.StartsWith("garage_car_", StringComparison.Ordinal) => GarageCar(o, car, baseTex),
            NamedTag when TemplateName(o) == "water.shadert" => new CityShader(CityShaderKind.Water, baseTex, -1, Vector4.One, Vector2.One),
            // city_specular (city.md "Specular"): pass 1 the base at basecolor 127, pass 2 the SpecularMap from the
            // next pass record (+0x24 → texture slot +0x08) with `texgen reflect`, added at basecolor alpha
            // (specularity 200 + 1) >> 1 = 100. Tint = (pass 1 colour scale 127 / 255, pass 2 alpha 100 / 128).
            NamedTag when TemplateName(o) == "city_specular.shadert" =>
                new CityShader(CityShaderKind.Specular, baseTex, SecondPassTexture(o), new Vector4(127 / 255f, 127 / 255f, 127 / 255f, 100 / 128f), Vector2.One),
            // city_texscroll_doublesided: `slides / slidet waveform %1 / %2 linear 1.0 time`, compiled into the
            // same +0x1C texture-matrix container as the light cards (SD: slidet 1.5 per second).
            NamedTag when TemplateName(o) == "city_texscroll_doublesided.shadert" =>
                new CityShader(CityShaderKind.Simple, baseTex, -1, Vector4.One, Vector2.One) { UvScroll = CardScroll(o).Scroll, UvScrollProblem = CardScroll(o).Problem },
            _ => new CityShader(CityShaderKind.Simple, baseTex, -1, Vector4.One, Vector2.One),
        };
    }

    /// <summary>
    /// Class 2 shaders (tag 0x7A1FC8) are template-driven: the draw FUN_002B3AE0 / FUN_002B3B30 runs template
    /// DAT_0070FB60[(flags &gt;&gt; 15) &amp; 0x7F] with the words from +8 as its % parameters ((flags &gt;&gt; 22) &amp; 7 of them,
    /// the texture ones flagged by flags &gt;&gt; 25). The table is loaded by FUN_002B43E8 from 0x3B34B4: 0 city_facade,
    /// 1 city_window, 2 city_window_daytime, 3 city_window_cutout, 4 city_road, 5 hdr_object, 6 doublesided,
    /// 7 double_sided_hdr_object, 8 doublesided_prop. `hdr_object` / `double_sided_hdr_object` set `basecolor %1 %2
    /// %3 %4` from the RGBA floats at +12 (0..255): the GS base colour mem 42 = rgb × 128 / 255 and alpha
    /// (a + 1) &gt;&gt; 1, which the city programs multiply into the vertex colour, so the tint in PS2 units is
    /// (rgb / 255, ((a + 1) &gt;&gt; 1) / 128). The other templates use basecolor 255 (no tint).
    /// </summary>
    private Vector4 TemplateTint(int o)
    {
        uint flags = U32(o + 4);
        int template = (int)(flags >> 15) & 0x7F, count = (int)(flags >> 22) & 7;
        if (template is not (5 or 7) || count < 5) return Vector4.One;
        var c = new Vector4(F(o + 12), F(o + 16), F(o + 20), F(o + 24));
        if (!float.IsFinite(c.X + c.Y + c.Z + c.W) || c.X is < 0 or > 255 || c.Y is < 0 or > 255 || c.Z is < 0 or > 255 || c.W is < 0 or > 255)
            return Vector4.One;
        int a = (int)c.W;
        return new Vector4(c.X / 255f, c.Y / 255f, c.Z / 255f, ((a + 1) >> 1) / 128f);
    }

    /// <summary>
    /// The `basecolor` of a compiled render-state stream (city.md "Compiled render states"): the template compiler
    /// FUN_002B04B0(ctx, id, value) appends [id][value] for values below 256, else [id | 0xC0][value, 4 bytes LE], and
    /// 0xFF ends the stream. `basecolor r g b a` is state 8 with r | g &lt;&lt; 8 | b &lt;&lt; 16 | ((a + 1) &gt;&gt; 1) &lt;&lt; 24
    /// (parser 0x2B17E0), so the tint in PS2 units is (r / 255, g / 255, b / 255, A / 128) as for hdr_object.
    /// </summary>
    internal Vector4? StateBaseColor(uint pointer)
    {
        if (!Valid(pointer)) return null;
        int p = Reb(pointer);
        for (int n = 0; n < 64 && p < _data.Length; n++)
        {
            byte op = _data[p];
            if (op == 0xFF) return null;
            bool wide = (op & 0xC0) != 0;
            int size = wide ? 4 : 1;
            if (p + 1 + size > _data.Length) return null;
            uint value = wide ? U32Unaligned(p + 1) : _data[p + 1];
            if ((op & 0x3F) == 8)
                return new Vector4((value & 0xFF) / 255f, ((value >> 8) & 0xFF) / 255f, ((value >> 16) & 0xFF) / 255f, (value >> 24) / 128f);
            p += 1 + size;
        }
        return null;
    }

    private uint U32Unaligned(int o) => o >= 0 && o + 4 <= _data.Length ? BinaryPrimitives.ReadUInt32LittleEndian(_data.AsSpan(o)) : 0;

    /// <summary>A named shader's second-pass texture: +0x24 → the next pass record, whose +0x08 is its texture slot.</summary>
    private int SecondPassTexture(int o)
    {
        uint next = U32(o + 0x24);
        return Valid(next) ? PassTexture(Reb(next)) : -1;
    }

    private int PassTexture(int record)
    {
        uint slot = U32(record + 8);
        return Valid(slot) ? Tex(Reb(slot)) : -1;
    }

    /// <summary>
    /// The garage libraries' parked car (GU-182, city.md "The parked car"): the base texture, the reflection drawn
    /// through `texgen reflect`, and Tint = (mode, lit, 0, 1). Modes: 0 base plus reflection by the base's alpha
    /// (`default_shiny`; `carpaint`, whose second pass overwrites the first with an opaque texture, unlit), 1 the
    /// reflection alone × 2 (`chrome`), 2 the reflection by its own alpha (`colored_glass`, whose first pass has
    /// basecolor alpha 0), 3 the base opaque (`rubber`, whose reflection is added by a frame alpha of 0), 4 the base by
    /// its alpha (`lit_textured`).
    /// </summary>
    private CityShader GarageCar(int o, string template, int baseTex)
    {
        int second = SecondPassTexture(o);
        CityShader Mode(int mode, bool lit, int texture, int layer) => layer == -1
            ? new CityShader(CityShaderKind.Simple, baseTex, -1, Vector4.One, Vector2.One)
            : new CityShader(CityShaderKind.GarageCar, texture, layer, new Vector4(mode, lit ? 1 : 0, 0, 1), Vector2.One);
        switch (template)
        {
            case "garage_car_default_shiny.shadert": return Mode(0, true, baseTex, second);
            case "garage_car_carpaint.shadert" when second != -1:
                // The pass records chain by +0x1C.
                uint third = U32(Reb(U32(o + 0x24)) + 0x1C);
                return Mode(0, false, second, Valid(third) ? PassTexture(Reb(third)) : -1);
            case "garage_car_chrome.shadert": return Mode(1, false, baseTex, baseTex);
            case "garage_car_colored_glass.shadert": return Mode(2, false, baseTex, second);
            case "garage_car_rubber.shadert": return Mode(3, false, baseTex, second);
            case "garage_car_lit_textured.shadert": return Mode(4, true, baseTex, baseTex);
            default: return Mode(0, false, baseTex, -1);
        }
    }

    /// <summary>The light factor of the parked car's lit passes: VU program 0's lit branch (0x2E2) with the rig the last
    /// HUD draw left, the immediate-mode default (ambient 0x3F, one white light along (0.49999, −0.70711, 0.49999),
    /// neither turned into the prop's space nor scaled for the raw ±127 normal bytes the program reads).</summary>
    public static float ParkedCarLight(Vector3 normal) =>
        Math.Min(63 / 255f + Math.Max(Vector3.Dot(normal * 127, new Vector3(-0.49999f, 0.70711f, -0.49999f)), 0), 1);

    /// <summary>A named (class 1) shader's template file name (a string pointer at +0x28), or null.</summary>
    public string? NamedTemplate(int materialId, int table = -1)
    {
        foreach (var (entries, count) in table >= 0 && table < _tables.Count ? [_tables[table]] : _tables)
        {
            if (materialId >= count) continue;
            uint p = U32(entries + 4 * materialId);
            if (!Valid(p)) continue;
            int o = Reb(p);
            return U32(o) - _delta == NamedTag ? TemplateName(o) : null;
        }
        return null;
    }

    /// <summary>A named (class 1) shader's template file name: a string pointer at +0x28.</summary>
    private string? TemplateName(int o)
    {
        uint p = U32(o + 0x28);
        if (!Valid(p)) return null;
        int s = Reb(p), e = s;
        while (e < _data.Length && e - s < 64 && _data[e] != 0) e++;
        return e < _data.Length && e > s ? System.Text.Encoding.ASCII.GetString(_data, s, e - s) : null;
    }

    private Vector4 Rgba(int o)
    {
        var c = new Vector4(F(o), F(o + 4), F(o + 8), F(o + 12));
        return c is { X: >= 0 and <= 255, Y: >= 0 and <= 255, Z: >= 0 and <= 255 } ? c / 255f : Vector4.One;
    }

    /// <summary>
    /// A card's UV animation: +0x1C → a texture-matrix container { +0 disabled, +4 scales, +8 slides (U), +0x0C
    /// scalet, +0x10 slidet (V), +0x14 rotation } applied by FUN_002AF440, which adds the slides / slidet waveform
    /// values to the U / V translation and wraps each into [0, 1]. Waveform records (0x18 bytes, FUN_002AEB80) are
    /// { a, b, c, d, e, type byte +0x14, inverse +0x15 } evaluated by FUN_002AEE00 as a·w(b·c + d) + e, where a
    /// non-float word is a parameter reference (0x200 → DAT_0070E528[0], the game clock in seconds). Every card
    /// on the disc uses linear slides / slidet with c = the clock and d = e = 0, so the result is a constant scroll
    /// of a·b per second; anything else is reported as a problem and left static.
    /// </summary>
    private (Vector2 Scroll, string? Problem) CardScroll(int o)
    {
        uint q = U32(o + 0x1C);
        if (!Valid(q)) return (Vector2.Zero, null);
        int c = Reb(q);
        if (U32(c) != 0) return (Vector2.Zero, null);
        string? problem = null;
        if (U32(c + 4) != 0 || U32(c + 0x0C) != 0 || U32(c + 0x14) != 0) problem = "scales / scalet / rotation waveform";
        float Speed(int slot)
        {
            uint r = U32(c + slot);
            if (r == 0) return 0;
            if (!Valid(r)) { problem ??= "invalid waveform pointer"; return 0; }
            int w = Reb(r);
            if (_data[w + 0x14] != 0 || _data[w + 0x15] != 0 || U32(w + 8) != 0x200 || F(w + 12) != 0 || F(w + 16) != 0)
            {
                problem ??= $"waveform type {_data[w + 0x14]} inverse {_data[w + 0x15]} c 0x{U32(w + 8):x}";
                return 0;
            }
            return F(w) * F(w + 4);
        }
        var v = new Vector2(Speed(8), Speed(0x10));
        return (problem is null ? v : Vector2.Zero, problem);
    }

    private float F(int o) => BitConverter.Int32BitsToSingle((int)U32(o));

    /// <summary>A texture object reached from a pointer field: directly, or through a binding (+0x0C).</summary>
    /// <summary>
    /// A base texture bound by name to `none`: the texture library's texture of that name, which FUN_002B7038 builds
    /// as an 8 × 8 PSMT4 image whose 16 palette entries are (255, 255, 255, 0x80): opaque white (FUN_002B66F0 maps the
    /// name to DAT_0070E5FC, set from that lookup by FUN_002B5CF0). Tokyo material 257.
    /// </summary>
    public const int NoneTexture = -2;

    private int Tex(int field)
    {
        uint q = U32(field);
        if (!Valid(q)) return -1;
        int target = Reb(q);
        if (U32(target) == CityTextures.Tag + _delta) return target;
        if (U32(target) == BindingTag + _delta && Valid(U32(target + 12)) && U32(Reb(U32(target + 12))) == CityTextures.Tag + _delta)
            return Reb(U32(target + 12));
        if (U32(target) == BindingTag + _delta && Valid(U32(target + 8)) && Reb(U32(target + 8)) + 5 <= _data.Length
            && _data.AsSpan(Reb(U32(target + 8)), 5).SequenceEqual("none\0"u8))
            return NoneTexture;
        return -1;
    }

    /// <summary>File offset of the material's base texture object, or -1.</summary>
    public int TextureObject(int materialId) => Shader(materialId)?.BaseTexture ?? -1;

    private uint U32(int o) => o >= 0 && o + 4 <= _data.Length ? BinaryPrimitives.ReadUInt32LittleEndian(_data.AsSpan(o)) : 0;
    private bool Valid(uint p) => p >= _base + 0x80 && p - _base < (uint)_data.Length - 4;
    private int Reb(uint p) => (int)(p - _base);
}

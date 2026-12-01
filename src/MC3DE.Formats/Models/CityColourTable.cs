using System.Globalization;
using System.Numerics;
using System.Text.RegularExpressions;

namespace MC3DE.Formats.Models;

/// <summary>
/// The city's 256-entry vertex colour table (city.md "Colour table"): city vertices carry an index (the +2 vector's W
/// byte) and VU programs 0 / 14 take colour = table[index] × mem 42 (128 with the default base colour), so in PS2
/// units (1 = 0x80) the vertex colour is the table entry. The table is the root's +0x30 source colours recoloured by
/// the variant's Hue / Saturation / Value (FUN_00257720).
/// </summary>
public static class CityColourTable
{
    /// <summary>The source table (root +0x30, 256 × vec4) of a city pack, or null.</summary>
    public static Vector4[]? ReadSource(byte[] data)
    {
        uint baseAddr = BitConverter.ToUInt32(data, 0);
        uint p = BitConverter.ToUInt32(data, 0x80 + 0x30);
        if (p < baseAddr) return null;
        long o = p - baseAddr + 0x80;
        if (o + 256 * 16 > data.Length) return null;
        var table = new Vector4[256];
        for (int k = 0; k < 256; k++)
        {
            int at = (int)o + 16 * k;
            table[k] = new Vector4(BitConverter.ToSingle(data, at), BitConverter.ToSingle(data, at + 4),
                BitConverter.ToSingle(data, at + 8), BitConverter.ToSingle(data, at + 12));
        }
        return table;
    }

    /// <summary>`Hue`, `Saturation` and `Value` from a lighting parFileIO (`tune/&lt;city&gt;_&lt;time&gt;_&lt;weather&gt;.parfileio`).</summary>
    public static (float Hue, float Saturation, float Value)? ReadHsv(string parfileio)
    {
        float? Get(string name)
        {
            var m = Regex.Match(parfileio, $@"(?m)^\s*{name}\s+(\S+)");
            return m.Success && float.TryParse(m.Groups[1].Value, NumberStyles.Float, CultureInfo.InvariantCulture, out var v) ? v : null;
        }
        return Get("Hue") is { } h && Get("Saturation") is { } s && Get("Value") is { } v ? (h, s, v) : null;
    }

    /// <summary>FUN_00257720: each entry to HSV, H / S / V scaled and capped at 1, back to RGB; alpha kept. The final
    /// lift c·(1 − k) + k (FUN_001D7B18) has k = DAT_006146F8 = 0, so it is the identity.</summary>
    public static Vector4[] Apply(IReadOnlyList<Vector4> source, float hue, float saturation, float value)
    {
        var output = new Vector4[source.Count];
        for (int i = 0; i < source.Count; i++)
        {
            var (h, s, v) = ToHsv(source[i].X, source[i].Y, source[i].Z);
            h = MathF.Min(h * hue, 1f);
            s = MathF.Min(s * saturation, 1f);
            v = MathF.Min(v * value, 1f);
            var (r, g, b) = ToRgb(h, s, v);
            output[i] = new Vector4(r, g, b, source[i].W);
        }
        return output;
    }

    /// <summary>FUN_00244BD0 (in place: x = H in 0..1, y = S, z = V).</summary>
    internal static (float H, float S, float V) ToHsv(float r, float g, float b)
    {
        float max = MathF.Max(MathF.Max(r, g), b);
        float min = MathF.Min(MathF.Min(r, g), b);
        float delta = max - min;
        if (delta == 0f) return (0f, 0f, max);
        float s = delta / max;
        float h;
        if (r == max) h = (max - b) / delta - (max - g) / delta;
        else if (g == max) h = (max - r) / delta - (max - b) / delta + 2f;
        else h = (max - g) / delta - (max - r) / delta + 4f;
        if (h < 0f) h += 6f;
        return (h / 6f, s, max);
    }

    /// <summary>FUN_00244CE8.</summary>
    internal static (float R, float G, float B) ToRgb(float h, float s, float v)
    {
        if (s == 0f) return (v, v, v);
        float p = v * (1f - s);
        float f6 = (h - (int)h) * 6f;
        int sector = (int)f6;
        float f = f6 - sector;
        float q = v * (1f - s * f);
        float t = v * (1f - s * (1f - f));
        return sector switch
        {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            5 => (v, p, q),
            _ => (h, s, v),   // the game's switch has no default: the HSV values stay in place
        };
    }
}

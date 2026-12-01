using System.Numerics;

namespace MC3DE.Formats.Models;

/// <summary>
/// CPU composition of two-layer city shaders into one texture, for renderers without multi-texturing.
/// <list type="bullet">
/// <item><b>Detail</b> (exact up to resolution): the layer is an alpha-only PSMT4 grain (RGB 0) tiled
/// <c>LayerScale</c> times over the base UVs and blended over it as <c>C = Cd * (1 - As)</c>.</item>
/// <item><b>Window</b>: shaderlib/city/city_window.shadert pass 2 samples the layer at texsrc 1 (the mesh's
/// second UV set), modulated by WindowTint, blended "destalpha one": <c>C = Cd + Cs * Ad</c>, where Ad is the
/// base's alpha (1 on window panes). That needs the layer at the second UVs per pixel, which one texture cannot
/// hold, so <see cref="WindowBase"/> keeps only the base pass (its alpha is the pane mask, not coverage) and the
/// layer is left out; the engine draws it exactly from the unbaked export.</item>
/// </list>
/// </summary>
public static class CityShaderBake
{
    public const int MaxSize = 512;

    public static (byte[] Rgba, int Width, int Height) Detail(byte[] baseRgba, int bw, int bh, byte[] detail, int dw, int dh, Vector2 scale)
    {
        float sx = scale.X is > 0 and < 64 ? scale.X : 1, sy = scale.Y is > 0 and < 64 ? scale.Y : 1;
        int w = Math.Min(MaxSize, Math.Max(bw, (int)(dw * sx))), h = Math.Min(MaxSize, Math.Max(bh, (int)(dh * sy)));
        var output = new byte[w * h * 4];
        for (int y = 0; y < h; y++)
        {
            float v = (y + 0.5f) / h;
            int by = Math.Min(bh - 1, (int)(v * bh));
            float dv = v * sy; int dy = Math.Min(dh - 1, (int)((dv - MathF.Floor(dv)) * dh));
            for (int x = 0; x < w; x++)
            {
                float u = (x + 0.5f) / w;
                int bx = Math.Min(bw - 1, (int)(u * bw));
                float du = u * sx; int dx = Math.Min(dw - 1, (int)((du - MathF.Floor(du)) * dw));
                int b = (by * bw + bx) * 4, d = (dy * dw + dx) * 4, o = (y * w + x) * 4;
                float keep = 1 - detail[d + 3] / 255f;
                output[o] = (byte)(baseRgba[b] * keep);
                output[o + 1] = (byte)(baseRgba[b + 1] * keep);
                output[o + 2] = (byte)(baseRgba[b + 2] * keep);
                output[o + 3] = 255;
            }
        }
        return (output, w, h);
    }

    /// <summary>The window shader's base pass alone: the base colour, opaque (its alpha only masks the layer).</summary>
    public static byte[] WindowBase(byte[] baseRgba)
    {
        var output = (byte[])baseRgba.Clone();
        for (int i = 3; i < output.Length; i += 4) output[i] = 255;
        return output;
    }
}

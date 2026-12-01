using System.Numerics;

namespace MC3DE.Formats.Models;

/// <summary>
/// CPU composition of two-layer city shaders into one texture, for renderers without multi-texturing.
/// <list type="bullet">
/// <item><b>Detail</b> (exact up to resolution): the layer is an alpha-only PSMT4 grain (RGB 0) tiled
/// <c>LayerScale</c> times over the base UVs and blended over it as <c>C = Cd * (1 - As)</c>.</item>
/// <item><b>Window</b> (approximate): shaderlib/city/city_window.shadert pass 2 samples the layer at texsrc 1
/// (the mesh's second UV set), modulated by WindowTint, blended "destalpha one": <c>C = Cd + Cs * Ad</c>, where
/// Ad is the base's alpha (1 on window panes). Without per-pixel second UVs, Cs is the layer's mean colour.
/// A renderer with two UV sets should sample the layer at Uv2 instead.</item>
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

    public static byte[] Window(byte[] baseRgba, byte[] layer, Vector4 tint)
    {
        var mean = Vector3.Zero;
        for (int i = 0; i < layer.Length; i += 4) mean += new Vector3(layer[i], layer[i + 1], layer[i + 2]);
        mean = mean / Math.Max(1, layer.Length / 4) * new Vector3(tint.X, tint.Y, tint.Z);
        var output = (byte[])baseRgba.Clone();
        for (int i = 0; i < output.Length; i += 4)
        {
            float a = output[i + 3] / 255f;      // destination alpha written by the base pass: 1 = window pane
            output[i] = (byte)Math.Clamp(output[i] + mean.X * a, 0, 255);
            output[i + 1] = (byte)Math.Clamp(output[i + 1] + mean.Y * a, 0, 255);
            output[i + 2] = (byte)Math.Clamp(output[i + 2] + mean.Z * a, 0, 255);
            output[i + 3] = 255;
        }
        return output;
    }
}

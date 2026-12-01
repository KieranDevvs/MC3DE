using System.Buffers.Binary;
using System.Numerics;

namespace MC3DE.Formats.Ps2;

/// <summary>
/// PS2 memory-card icon model (`psx2icon/*.psi`, the system browser's icon format; psx2icon.md):
/// <code>
/// u32 0x00010000  u32 shapes  u32 textureType  f32 1.0  u32 vertices
/// vertices × { shapes × s16 xyzw   s16 normal xyzw   s16 u v   u8 rgba }     (fixed point / 4096)
/// u32 id 1  u32 frameLength  f32 speed  u32 offset  u32 frames   frames × { u32 shape  u32 keys  keys × f32 time value }
/// texture 128 × 128 RGB5A1: textureType bit 3 → u32 size + RLE u16 (code bit 15: copy 0x10000 − code values,
///                                        else repeat the next value code times); otherwise raw
/// </code>
/// </summary>
public sealed class Ps2Icon
{
    public int Shapes;
    public uint TextureType;
    public List<Vector3[]> ShapePositions = [];
    public List<Vector2> Uvs = [];
    public List<uint> Colours = [];
    public required byte[] TextureRgba { get; init; }

    public static Ps2Icon Read(byte[] d)
    {
        int o = 0;
        uint U() { uint v = BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o)); o += 4; return v; }
        short S() { short v = BinaryPrimitives.ReadInt16LittleEndian(d.AsSpan(o)); o += 2; return v; }
        if (U() != 0x0001_0000) throw new InvalidDataException("not a PS2 icon");
        int shapes = (int)U();
        uint type = U();
        U();
        int verts = (int)U();
        var pos = new Vector3[shapes][];
        for (int s = 0; s < shapes; s++) pos[s] = new Vector3[verts];
        var uvs = new List<Vector2>();
        var cols = new List<uint>();
        for (int v = 0; v < verts; v++)
        {
            for (int s = 0; s < shapes; s++) { pos[s][v] = new Vector3(S(), S(), S()) / 4096f; S(); }
            o += 8; // normal
            uvs.Add(new Vector2(S(), S()) / 4096f);
            cols.Add(U());
        }
        U(); U(); U(); U();
        int frames = (int)U();
        for (int f = 0; f < frames; f++) { U(); int keys = (int)U(); o += keys * 8; }
        var pixels = new ushort[128 * 128];
        if ((type & 8) != 0)
        {
            int end = o + 4 + (int)U(), n = 0;
            while (o < end && n < pixels.Length)
            {
                ushort code = (ushort)S();
                if ((code & 0x8000) != 0) for (int i = 0; i < 0x10000 - code; i++) pixels[n++] = (ushort)S();
                else { ushort v = (ushort)S(); for (int i = 0; i < code; i++) pixels[n++] = v; }
            }
            if (n != pixels.Length) throw new InvalidDataException($"texture decoded {n} pixels");
        }
        else
            for (int i = 0; i < pixels.Length; i++) pixels[i] = (ushort)S();
        var rgba = new byte[pixels.Length * 4];
        for (int i = 0; i < pixels.Length; i++)
        {
            int p = pixels[i];
            rgba[4 * i] = (byte)((p & 31) << 3);
            rgba[4 * i + 1] = (byte)(((p >> 5) & 31) << 3);
            rgba[4 * i + 2] = (byte)(((p >> 10) & 31) << 3);
            rgba[4 * i + 3] = 255;
        }
        return new Ps2Icon { Shapes = shapes, TextureType = type, ShapePositions = [.. pos], Uvs = uvs, Colours = cols, TextureRgba = rgba };
    }
}

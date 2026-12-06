using System.Buffers.Binary;
using MC3DE.Formats.Ps2;

namespace MC3DE.Formats.Archives;

/// <summary>A character of a Flash pack (docs/formats/flash.md): its id in the root's table, kind byte and address.</summary>
public sealed record FlashCharacter(int Id, int Kind, uint Address);

/// <summary>A frame record (place / place with clip actions / remove / do action): kind byte and address.</summary>
public sealed record FlashRecord(int Kind, uint Address);

/// <summary>A place-object record (FUN_00212D20): flags byte +1 (bit 0 scale, bit 1 rotate / skew), depth u16 +0xC,
/// character id u16 +0xE (0xFFFF = modify the object at that depth), the matrix (a, b, c, d, tx, ty) from the s16
/// values at +0x10 (scale / rotate in 8.8 fixed point, translation in twips × 0.05), and the 8-byte colour transform
/// at +0x14 (signed multipliers, 64 = 1.0, then adds in units of 4; FUN_0020E458).</summary>
public sealed record FlashPlace(int Depth, int CharacterId, float[]? Matrix, byte[]? ColorTransform);

/// <summary>A bitmap character (kind 4) decoded to RGBA.</summary>
public sealed record FlashBitmap(int Id, int Width, int Height, Psm Psm, byte[] Rgba);

/// <summary>
/// Reader for the front end's Flash packs (`flash/*.pck`): a memory image (header {base, version 6, 1, size}) whose
/// objects begin with a kind byte; the game fixes it up with FUN_0020B840 (docs/formats/flash.md).
/// </summary>
public sealed class FlashPack
{
    private readonly byte[] _data;

    public uint Base { get; }
    public uint Size { get; }
    /// <summary>The stage rectangle (x min, x max, y min, y max; root +0x18..+0x24) and the frame rate (u16 +0x28, 8.8).</summary>
    public float[] Stage { get; }
    public float FrameRate { get; }
    public IReadOnlyList<FlashCharacter> Characters { get; }

    public FlashPack(byte[] data)
    {
        _data = data;
        Base = BinaryPrimitives.ReadUInt32LittleEndian(data);
        Size = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(0x0C));
        if (BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(4)) != 6 || U8(Base) != 0)
            throw new InvalidDataException("not a Flash pack (version 6, root kind 0)");
        Stage = [F32(Base + 0x18), F32(Base + 0x1C), F32(Base + 0x20), F32(Base + 0x24)];
        FrameRate = U16(Base + 0x28) / 256f;
        uint table = U32(Base + 0x10);
        int count = U16(Base + 0x2A);
        var chars = new List<FlashCharacter>();
        for (int i = 1; i < count; i++)
        {
            uint p = U32(table + (uint)(4 * i));
            if (p != 0) chars.Add(new FlashCharacter(i, U8(p), p));
        }
        Characters = chars;
    }

    public bool Contains(uint address) => address >= Base && address < Base + Size;
    private int Offset(uint address) => Contains(address) ? (int)(address - Base + 0x80) : throw new InvalidDataException($"address 0x{address:x} outside the pack");
    public byte U8(uint a) => _data[Offset(a)];
    public ushort U16(uint a) => BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(Offset(a)));
    public short S16(uint a) => BinaryPrimitives.ReadInt16LittleEndian(_data.AsSpan(Offset(a)));
    public uint U32(uint a) => BinaryPrimitives.ReadUInt32LittleEndian(_data.AsSpan(Offset(a)));
    public float F32(uint a) => BinaryPrimitives.ReadSingleLittleEndian(_data.AsSpan(Offset(a)));
    public ReadOnlySpan<byte> Bytes(uint a, int n) => _data.AsSpan(Offset(a), n);

    /// <summary>The frames of a sprite (kind 2) or the root: u16 +0x08 count, +0x0C an array of 8-byte frames whose +4
    /// is the first record of a list linked through each record's +4 (FUN_0020FA60 / FUN_002116B0).</summary>
    public List<List<FlashRecord>> Frames(uint sprite)
    {
        var frames = new List<List<FlashRecord>>();
        int n = U16(sprite + 8);
        uint array = U32(sprite + 0x0C);
        for (int f = 0; f < n && array != 0; f++)
        {
            var list = new List<FlashRecord>();
            uint r = U32(array + (uint)(8 * f) + 4);
            while (r != 0 && list.Count < 100000)
            {
                list.Add(new FlashRecord(U8(r), r));
                r = U32(r + 4);
            }
            frames.Add(list);
        }
        return frames;
    }

    /// <summary>A place-object record's fields (record kinds 0 and 1).</summary>
    public FlashPlace Place(uint record)
    {
        int flags = U8(record + 1);
        uint m = U32(record + 0x10);
        float[]? matrix = null;
        if (m != 0)
        {
            uint k = m;
            float a = 1, d = 1, b = 0, c = 0;
            if ((flags & 1) != 0) { a = S16(k) / 256f; d = S16(k + 2) / 256f; k += 4; }
            if ((flags & 2) != 0) { b = S16(k) / 256f; c = S16(k + 2) / 256f; k += 4; }
            matrix = [a, b, c, d, S16(k) * 0.05f, S16(k + 2) * 0.05f];
        }
        uint cx = U32(record + 0x14);
        return new FlashPlace(U16(record + 0x0C), U16(record + 0x0E) == 0xFFFF ? -1 : U16(record + 0x0E), matrix, cx == 0 ? null : Bytes(cx, 8).ToArray());
    }

    /// <summary>A bitmap character (kind 4): +0x08 → the texture object, +0x0C / +0x0E the size, +0x28 the texels (the
    /// inline image record +0x20's +8).</summary>
    public FlashBitmap Bitmap(FlashCharacter c)
    {
        if (c.Kind != 4) throw new ArgumentException("not a bitmap", nameof(c));
        return Texture(U32(c.Address + 8), U32(c.Address + 0x28), c.Id);
    }

    /// <summary>An engine texture object (FUN_0052C838: TEX0 at +0x40, the CLUT record at +0x90 with its entries from
    /// +0x10, the image record at +0x94 whose +8 is the first level's texels unless `texels` is given). The image
    /// record's u16 +0x30 is 0x0101 when the texels were stored for an upload as PSMCT32 (swizzled; 25,206 PSMT8
    /// bitmaps and every font page), else the native format code (5 PSMT8, 6 PSMT4) with linear texels (8,806 PSMT8 and
    /// all 201 PSMT4 bitmaps); the CLUT is CSM1-ordered for PSMT8 and linear (16 entries) for PSMT4.</summary>
    public FlashBitmap Texture(uint tex, uint texels = 0, int id = 0)
    {
        var tex0 = new Tex0(BinaryPrimitives.ReadUInt64LittleEndian(Bytes(tex + 0x40, 8)));
        int w = tex0.Width, h = tex0.Height;
        uint image = U32(tex + 0x94);
        if (texels == 0) texels = U32(image + 8);
        bool swizzled = U16(image + 0x30) == 0x0101;
        uint clut = U32(tex + 0x90) + 0x10;
        var rgba = new byte[w * h * 4];
        switch (tex0.Psm)
        {
            case Psm.T8:
            {
                var idx = swizzled ? Gs.UnswizzleT8(Bytes(texels, w * h), w, h) : Bytes(texels, w * h).ToArray();
                var pal = Bytes(clut, 1024);
                for (int i = 0; i < w * h; i++) Put(rgba, i, pal, Gs.Csm1(idx[i]) * 4);
                break;
            }
            case Psm.T4:
            {
                var pal = Bytes(clut, 64);
                if (swizzled)
                {
                    var idx = Gs.UnswizzleT4(Bytes(texels, w * h / 2), w, h);
                    for (int i = 0; i < w * h; i++) Put(rgba, i, pal, idx[i] * 4);
                }
                else
                {
                    var src = Bytes(texels, w * h / 2);
                    for (int i = 0; i < w * h; i++) Put(rgba, i, pal, ((src[i >> 1] >> ((i & 1) * 4)) & 0xF) * 4);
                }
                break;
            }
            default:
                throw new NotSupportedException($"texture format {tex0.Psm}");
        }
        return new FlashBitmap(id, w, h, tex0.Psm, rgba);
    }

    /// <summary>A font's (kind 5) pre-rendered page for a text height (twips): the page pointers at +0xA0 (count s16
    /// +0x98), each with its size s16 +0x08 (FUN_00210820 picks the page whose size equals the height).</summary>
    public uint FontPage(uint font, int height)
    {
        int n = S16(font + 0x98);
        for (int i = 0; i < n; i++)
        {
            uint page = U32(font + 0xA0 + (uint)(4 * i));
            if (page != 0 && S16(page + 8) == height) return page;
        }
        return 0;
    }

    private static void Put(byte[] rgba, int i, ReadOnlySpan<byte> pal, int c)
    {
        rgba[i * 4] = pal[c]; rgba[i * 4 + 1] = pal[c + 1]; rgba[i * 4 + 2] = pal[c + 2];
        rgba[i * 4 + 3] = Gs.Alpha(pal[c + 3]);
    }
}

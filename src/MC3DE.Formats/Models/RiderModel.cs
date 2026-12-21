using System.Buffers.Binary;
using System.Numerics;

namespace MC3DE.Formats.Models;

/// <summary>
/// One vertex of a rider mesh in bind pose. Bones are skeleton indices (the stream holds the VU matrix address,
/// bone × 4); the weights sum to 1 (the third is the remainder of 128).
/// </summary>
public readonly record struct RiderVertex(Vector3 Position, Vector2 Uv, Vector3 Normal, int Bone0, int Bone1, int Bone2,
    float Weight0, float Weight1, float Weight2);

/// <summary>
/// A skeleton bone (the 0x44-byte run-time bone record, anim.md): model-space bind position (+0x00), name (+0x0C),
/// DOF flags (+0x10), next sibling (+0x14), first child (+0x18), parent (+0x1C), local offset (+0x20), euler (+0x2C),
/// index (+0x38), mirror partner (+0x3C, −1 none). Every rider bone's euler is zero, so the bind pose is the offsets.
/// </summary>
public sealed record RiderBone(int Index, string Name, int Parent, Vector3 BindPosition, Vector3 Offset, Vector3 Euler,
    ushort Flags, int Mirror);

/// <summary>A shader's <c>%0</c> texture: the texture object's slot offset when it is in the slot, and the binding's name.</summary>
public sealed record RiderTextureRef(int? ObjectOffset, string? Name);

/// <summary>
/// A rider shader instance's class and compiled passes (vu1.md "`skinned_fresnel` (program 9) and the rider shader
/// classes"): the class id (instance +4, low 7 bits: 0x31 `rider_skin` … 0x3B `rider_cloth_detailmap`, 1 the base
/// class), each layer's stored basecolor (state 8 of its stream: RGBA bytes, the alpha already halved; null when the
/// pass has none) and GS ALPHA word (state 3), and the second layer's texture (instance +0x24 → layer: array +8, count
/// byte +0x18).
/// </summary>
public sealed record RiderShaderPasses(int ClassId, byte[]? FirstBase, uint? FirstBlend, byte[]? SecondBase, uint? SecondBlend,
    RiderTextureRef? SecondTexture);

/// <summary>One VU packet: a triangle strip whose vertices with <see cref="Adc"/> set close no triangle.</summary>
public sealed record RiderPacket(RiderVertex[] Vertices, bool[] Adc)
{
    /// <summary>Triangle indices into <see cref="Vertices"/> (strip order, alternate triangles not flipped).</summary>
    public IEnumerable<(int A, int B, int C)> Triangles()
    {
        for (int i = 2; i < Vertices.Length; i++)
            if (!Adc[i]) yield return (i - 2, i - 1, i);
    }
}

/// <summary>
/// The skinned rider model streamed from a `rider.ppf` slot (F-19, port-checklist; vu1.md for the stream layout).
/// <code>
/// block (at the stream record's block offset): +0x00 the block's stored address, +0x0C size; object at +0x20:
///   +0x08 → shader list, +0x10 → mesh container, +0x40 bounding sphere (x, y, z, r), +0x68 → skeleton
/// skeleton: +0x08 → the bone records (inline at +0x20), +0x10 u32 bone count (0x44 bytes each, <see cref="RiderBone"/>)
/// mesh container +0x0C → { tag, 0x122, u32 batch count, → u16 table, → list of { → batch, u16, u16 } }
/// batch: { → batch + 0x10, u16 qword count, u16 ×3 }, then a VIF chain of packets:
///   UNPACK V4-32 ×2 → base (header), V4-16 → base + 0x56 (xyz × 2⁻¹⁴, w bone 0 × 4),
///   V4-16 → base + 0x2C (uv × 1/4096), unsigned V4-8 → base + 0x80 (w0, w1 of 128, bone 1 × 4, bone 2 × 4),
///   V3-8 → base + 2 (normal × 127, bit 0 of x = ADC), ITOP, MSCAL 8
/// </code>
/// Stored pointers A sit at block offset + 0x20 + (A − stored address).
/// </summary>
public sealed class RiderModel
{
    public const float PositionScale = 1f / 16384f;
    public const float UvScale = 1f / 4096f;

    public required Vector4 BoundingSphere { get; init; }
    public required IReadOnlyList<RiderBone> Bones { get; init; }
    public int BoneCount => Bones.Count;
    public required IReadOnlyList<IReadOnlyList<RiderPacket>> Batches { get; init; }

    /// <summary>The shader list's template names (object +0x08 → { tag, → instances, u16 count }; instance +0x28 → name).</summary>
    public required IReadOnlyList<string> Shaders { get; init; }

    /// <summary>
    /// Per shader, its <c>%0</c> texture: the first entry of the instance's texture list (+0x10), either a texture
    /// object in the slot (tag <see cref="Archives.PpfPack.TextureVtable"/>, no name) or a binding { tag, u16, → name,
    /// → texture } to one in the slot or to a shared runtime texture (`__envmap__`, `fx_rider_*`; ObjectOffset null).
    /// </summary>
    public required IReadOnlyList<RiderTextureRef> ShaderTextures { get; init; }

    /// <summary>Per shader, its class and passes.</summary>
    public IReadOnlyList<RiderShaderPasses> ShaderPasses { get; init; } = [];

    /// <summary>Per batch, its index into <see cref="Shaders"/> (the u16 table at the batch object's +0x0C).</summary>
    public required IReadOnlyList<int> BatchShaders { get; init; }

    public int VertexCount => Batches.Sum(b => b.Sum(p => p.Vertices.Length));
    public int TriangleCount => Batches.Sum(b => b.Sum(p => p.Triangles().Count()));

    /// <summary>Reads the model block at <paramref name="blockOffset"/> of a `rider.ppf` slot.</summary>
    public static RiderModel Read(ReadOnlySpan<byte> slot, int blockOffset)
    {
        uint stored = U32(slot, blockOffset);
        int obj = blockOffset + 0x20;
        int Ptr(ReadOnlySpan<byte> s, int at) => checked((int)(U32(s, at) - stored) + obj);

        var sphere = new Vector4(F32(slot, obj + 0x40), F32(slot, obj + 0x44), F32(slot, obj + 0x48), F32(slot, obj + 0x4C));
        int skeleton = Ptr(slot, obj + 0x68);
        int boneCount = (int)U32(slot, skeleton + 0x10);
        int firstBone = Ptr(slot, skeleton + 0x08);
        var bones = ReadBones(slot, firstBone, boneCount, (long)stored - obj);

        int container = Ptr(slot, obj + 0x10);
        int batchObject = Ptr(slot, container + 0x0C);
        int count = (int)U32(slot, batchObject + 0x08);
        int list = Ptr(slot, batchObject + 0x10);
        var shaders = new List<string>();
        int shaderList = Ptr(slot, obj + 0x08), instances = Ptr(slot, shaderList + 4);
        for (int i = 0, n = BinaryPrimitives.ReadUInt16LittleEndian(slot[(shaderList + 8)..]); i < n; i++)
            shaders.Add(CString(slot, Ptr(slot, Ptr(slot, instances + i * 4) + 0x28)));
        var shaderTextures = new List<RiderTextureRef>();
        var passes = new List<RiderShaderPasses>();
        RiderTextureRef Bound(ReadOnlySpan<byte> s, int entry)
        {
            if (U32(s, entry) == Archives.PpfPack.TextureVtable) return new RiderTextureRef(entry, null);
            long target = (long)U32(s, entry + 0x0C) - stored + obj;
            return new RiderTextureRef(target >= 0 && target < s.Length ? (int)target : null, CString(s, Ptr(s, entry + 0x08)));
        }
        // A compiled state stream: an id byte (low 6 bits; either top bit set: a 4-byte value, else 1 byte), 0xFF ends
        // (FUN_003BF330's walk). Returns state 8 (basecolor bytes) and state 3 (the GS ALPHA word).
        (byte[]? Base, uint? Blend) States(ReadOnlySpan<byte> s, int at)
        {
            byte[]? bc = null; uint? blend = null;
            for (int guard = 0; guard < 64 && at >= 0 && at < s.Length && s[at] != 0xFF; guard++)
            {
                int id = s[at] & 0x3F;
                if ((s[at] & 0xC0) != 0)
                {
                    if (id == 8) bc = s.Slice(at + 1, 4).ToArray();
                    if (id == 3) blend = U32(s, at + 1);
                    at += 5;
                }
                else at += 2;
            }
            return (bc, blend);
        }
        for (int i = 0; i < shaders.Count; i++)
        {
            int inst = Ptr(slot, instances + i * 4);
            var (firstBase, firstBlend) = States(slot, Ptr(slot, inst + 0x08));
            byte[]? secondBase = null; uint? secondBlend = null; RiderTextureRef? secondTexture = null;
            if (U32(slot, inst + 0x24) != 0)
            {
                int layer = Ptr(slot, inst + 0x24);
                (secondBase, secondBlend) = States(slot, Ptr(slot, layer));
                if (slot[layer + 0x18] > 0) secondTexture = Bound(slot, Ptr(slot, Ptr(slot, layer + 8)));
            }
            passes.Add(new RiderShaderPasses((int)(U32(slot, inst + 4) & 0x7F), firstBase, firstBlend, secondBase, secondBlend, secondTexture));
        }
        for (int i = 0; i < shaders.Count; i++)
        {
            int entry = Ptr(slot, Ptr(slot, Ptr(slot, instances + i * 4) + 0x10));
            if (U32(slot, entry) == Archives.PpfPack.TextureVtable) { shaderTextures.Add(new RiderTextureRef(entry, null)); continue; }
            string bound = CString(slot, Ptr(slot, entry + 0x08));
            long target = (long)U32(slot, entry + 0x0C) - stored + obj;
            shaderTextures.Add(new RiderTextureRef(target >= 0 && target < slot.Length ? (int)target : null, bound));
        }
        int table = Ptr(slot, batchObject + 0x0C);
        var batchShaders = new int[count];
        for (int i = 0; i < count; i++) batchShaders[i] = BinaryPrimitives.ReadUInt16LittleEndian(slot[(table + i * 2)..]);
        var batches = new List<IReadOnlyList<RiderPacket>>(count);
        for (int i = 0; i < count; i++)
        {
            int batch = Ptr(slot, list + i * 8);
            int qwords = BinaryPrimitives.ReadUInt16LittleEndian(slot[(batch + 4)..]);
            batches.Add(ReadChain(slot, batch + 0x10, batch + 0x10 + qwords * 16));
        }
        return new RiderModel { BoundingSphere = sphere, Bones = bones, Batches = batches, Shaders = shaders, BatchShaders = batchShaders, ShaderTextures = shaderTextures, ShaderPasses = passes };
    }

    /// <summary>
    /// The rider stream records in `decal.pck` (pack 6 of the vehicle pack table, FUN_002CADB0): slot → the model
    /// block's offset, the lowest block offset among the slot's records (the others are the 0x7AA6C8 blocks).
    /// A record is { tag, loaded pointer 0, block offset, handle = pack &lt;&lt; 23 | slot }.
    /// </summary>
    public static IReadOnlyDictionary<int, int> ModelBlocks(ReadOnlySpan<byte> decalPck)
    {
        const int RiderPack = 6;
        var blocks = new Dictionary<int, int>();
        for (int o = 0; o + 16 <= decalPck.Length; o += 4)
        {
            uint tag = U32(decalPck, o), handle = U32(decalPck, o + 12);
            if ((tag >> 16) != 0x7A || U32(decalPck, o + 4) != 0 || handle >> 23 != RiderPack) continue;
            int slot = (int)(handle & 0x7FFFFF), offset = (int)U32(decalPck, o + 8);
            if (slot >= 0x1000 || (offset & 0xF) != 0) continue;
            blocks[slot] = blocks.TryGetValue(slot, out int prev) ? Math.Min(prev, offset) : offset;
        }
        return blocks;
    }

    /// <summary>
    /// Each slot's streamed cloth clip blocks (stream records tagged 0x7AA6C8 for the rider pack), in slot order: the
    /// slow / med / fast clips the rider plays as states 0x12..0x14 (records at rider +0x184 / +0x188 / +0x18C, F-19).
    /// Each block's object (block + 0x20) is a clip tagged 0x7AF350 in the <see cref="Animation.PackClip"/> layout.
    /// </summary>
    public static IReadOnlyDictionary<int, int[]> ClothBlocks(ReadOnlySpan<byte> decalPck)
    {
        const int RiderPack = 6;
        var blocks = new Dictionary<int, SortedSet<int>>();
        for (int o = 0; o + 16 <= decalPck.Length; o += 4)
        {
            uint tag = U32(decalPck, o), handle = U32(decalPck, o + 12);
            if (tag != 0x7AA6C8 || U32(decalPck, o + 4) != 0 || handle >> 23 != RiderPack) continue;
            int slot = (int)(handle & 0x7FFFFF), offset = (int)U32(decalPck, o + 8);
            if (slot >= 0x1000 || (offset & 0xF) != 0) continue;
            if (!blocks.TryGetValue(slot, out var set)) blocks[slot] = set = new SortedSet<int>();
            set.Add(offset);
        }
        return blocks.ToDictionary(b => b.Key, b => b.Value.ToArray());
    }

    /// <summary>The cloth clip in a slot's block (<see cref="ClothBlocks"/>).</summary>
    public static Animation.PackClip ReadCloth(byte[] slot, int block)
    {
        if (U32(slot, block + 0x20) != Animation.PackClip.StreamedTag)
            throw new InvalidDataException($"block 0x{block:X} holds no streamed clip");
        return Animation.PackClip.Read(slot, block + 0x20, (long)U32(slot, block) - (block + 0x20));
    }

    /// <summary>
    /// Decodes a skinned VIF chain (the riders' and the pedestrians' MSCAL 8 packets). Each packet opens with two
    /// 32-bit header words unpacked to its VU base: as V4-32 in the riders, as S-32 in the pedestrian packs.
    /// </summary>
    /// <summary>Reads <paramref name="count"/> 0x44-byte bone records at <paramref name="first"/>; stored pointers
    /// map to offsets as <c>pointer − bias</c>.</summary>
    internal static List<RiderBone> ReadBones(ReadOnlySpan<byte> s, int first, int count, long bias)
    {
        var bones = new List<RiderBone>(count);
        for (int i = 0; i < count; i++)
        {
            int r = first + i * 0x44;
            string name = CString(s, checked((int)(U32(s, r + 0x0C) - bias)));
            int parentIndex = U32(s, r + 0x1C) == 0 ? -1 : (checked((int)(U32(s, r + 0x1C) - bias)) - first) / 0x44;
            byte mirror = s[r + 0x3C];
            bones.Add(new RiderBone(BinaryPrimitives.ReadUInt16LittleEndian(s[(r + 0x38)..]), name, parentIndex,
                Vec3(s, r), Vec3(s, r + 0x20), Vec3(s, r + 0x2C),
                BinaryPrimitives.ReadUInt16LittleEndian(s[(r + 0x10)..]), mirror == 0xFF ? -1 : mirror));
        }
        return bones;
    }

    internal static List<RiderPacket> ReadChain(ReadOnlySpan<byte> s, int k, int end)
    {
        var packets = new List<RiderPacket>();
        int baseAddr = -1;
        short[]? pos = null, uv = null; byte[]? weights = null; sbyte[]? normals = null;
        int[] row = new int[4];
        int mode = 0;
        while (k + 4 <= end)
        {
            uint w = U32(s, k);
            int cmd = (int)(w >> 24) & 0x7F, num = (int)(w >> 16) & 0xFF, imm = (int)(w & 0xFFFF);
            k += 4;
            if (cmd >= 0x60)
            {
                int vn = (cmd >> 2) & 3, vl = cmd & 3, n = num == 0 ? 256 : num, addr = imm & 0x3FF;
                int elem = vl switch { 0 => 4, 1 => 2, 2 => 1, _ => 2 } * (vn + 1);
                var data = s.Slice(k, elem * n);
                k += (elem * n + 3) & ~3;
                if (vl == 0 && (vn == 3 || vn == 0) && n == 2)
                {
                    Flush();
                    baseAddr = addr;
                    continue;
                }
                int at = addr - baseAddr;
                // Positions and UVs may come in chunks at any vertex index and width (slot 12 sends single UV quads
                // as V4-32, others fill with STROW + STMOD 2 byte deltas).
                if (vn == 3 && vl != 3 && at >= 0x56 && at < 0x80)
                    Put(ref pos, at - 0x56, Values(data, vl, n * 4, mode == 2 ? row : null, 4));
                else if (vn is 1 or 3 && vl != 3 && at >= 0x2C && at < 0x56)
                    Put(ref uv, at - 0x2C, Widen(Values(data, vl, n * (vn + 1), mode == 2 ? row : null, vn + 1), vn + 1));
                else if (vn == 3 && vl == 2 && at == 0x80) weights = data.ToArray();
                else if (vn == 2 && vl == 2 && at == 0x02) normals = (sbyte[])(Array)data.ToArray();
                else throw new InvalidDataException($"Unexpected rider unpack 0x{cmd:X2} at VU base + 0x{at:X}.");
            }
            else
            {
                switch (cmd)
                {
                    case 0x30: for (int i = 0; i < 4; i++) row[i] = (int)U32(s, k + i * 4); k += 16; break; // STROW
                    case 0x31: k += 16; break;                    // STCOL
                    case 0x05: mode = imm & 3; break;             // STMOD
                    case 0x20: k += 4; break;                     // STMASK
                    case 0x00 or 0x01 or 0x04 or 0x10 or 0x11 or 0x13 or 0x14 or 0x17: break;
                    default: throw new InvalidDataException($"Unexpected VIF code 0x{cmd:X2} in a rider batch.");
                }
            }
        }
        Flush();
        return packets;

        void Flush()
        {
            if (baseAddr < 0) return;
            if (pos is null || uv is null || weights is null || normals is null || uv.Length < pos.Length)
                throw new InvalidDataException("Incomplete rider packet.");
            int n = pos.Length / 4;
            var verts = new RiderVertex[n];
            var adc = new bool[n];
            for (int i = 0; i < n; i++)
            {
                int w0 = weights[i * 4], w1 = weights[i * 4 + 1], w2 = Math.Max(0, 128 - w0 - w1);
                var normal = new Vector3(normals[i * 3] & ~1, normals[i * 3 + 1], normals[i * 3 + 2]);
                adc[i] = (normals[i * 3] & 1) != 0;
                verts[i] = new RiderVertex(
                    new Vector3(pos[i * 4], pos[i * 4 + 1], pos[i * 4 + 2]) * PositionScale,
                    new Vector2(uv[i * 4], uv[i * 4 + 1]) * UvScale,
                    normal == Vector3.Zero ? Vector3.UnitY : Vector3.Normalize(normal),
                    pos[i * 4 + 3] / 4, weights[i * 4 + 2] / 4, weights[i * 4 + 3] / 4,
                    w0 / 128f, w1 / 128f, w2 / 128f);
            }
            packets.Add(new RiderPacket(verts, adc));
            pos = uv = null; weights = null; normals = null;
        }
    }

    /// <summary>Writes <paramref name="values"/> (4 per vertex) at vertex <paramref name="index"/>, growing the array.</summary>
    private static void Put(ref short[]? target, int index, short[] values)
    {
        int need = index * 4 + values.Length;
        if (target is null) target = new short[need];
        else if (target.Length < need) Array.Resize(ref target, need);
        values.CopyTo(target, index * 4);
    }

    /// <summary>
    /// Signed 32-, 16- or 8-bit components (VIF vl 0, 1, 2), added to the VIF row in difference mode (STMOD 2: the
    /// row accumulates and is written).
    /// </summary>
    private static short[] Values(ReadOnlySpan<byte> data, int vl, int count, int[]? accumulate, int components)
    {
        var r = new short[count];
        for (int i = 0; i < count; i++)
        {
            int v = vl switch
            {
                0 => BinaryPrimitives.ReadInt32LittleEndian(data[(i * 4)..]),
                1 => BinaryPrimitives.ReadInt16LittleEndian(data[(i * 2)..]),
                _ => (sbyte)data[i],
            };
            if (accumulate is not null) { accumulate[i % components] += v; v = accumulate[i % components]; }
            r[i] = (short)v;
        }
        return r;
    }

    /// <summary>Pads <paramref name="components"/>-wide vectors to 4 (z, w 0).</summary>
    private static short[] Widen(short[] values, int components)
    {
        if (components == 4) return values;
        var r = new short[values.Length / components * 4];
        for (int i = 0; i < values.Length / components; i++)
            for (int c = 0; c < components; c++) r[i * 4 + c] = values[i * components + c];
        return r;
    }

    private static uint U32(ReadOnlySpan<byte> s, int at) => BinaryPrimitives.ReadUInt32LittleEndian(s[at..]);
    private static string CString(ReadOnlySpan<byte> s, int at) => System.Text.Encoding.ASCII.GetString(s[at..][..s[at..].IndexOf((byte)0)]);
    private static Vector3 Vec3(ReadOnlySpan<byte> s, int at) => new(F32(s, at), F32(s, at + 4), F32(s, at + 8));
    private static float F32(ReadOnlySpan<byte> s, int at) => BinaryPrimitives.ReadSingleLittleEndian(s[at..]);
}

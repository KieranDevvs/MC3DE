using System.Buffers.Binary;
using System.Numerics;

namespace MC3DE.Formats.Models;

/// <summary>
/// One VU batch: vertices sent in a single VIF upload, drawn as triangle strips.
/// <paramref name="Adc"/> is the GS "don't draw" bit per vertex (true = no triangle ends here; strips start with two).
/// </summary>
public sealed record PckBatch(Vector3[] Positions, Vector2[] Uvs, Vector4[] Colours, Vector3[] Normals, byte[] Flags, bool[] Adc, Vector2[]? Uvs2 = null)
{
    /// <summary>City batches: the +2 vector's W byte, an index into the city colour table (VU memory 896 + W,
    /// read by programs 0 / 14; city.md "Colour table"). Null for batches without the +2 stream.</summary>
    public byte[]? Light { get; init; }
}

/// <summary>A material of a compiled mesh: a shader/texture slot index and its VU batches.</summary>
public sealed record PckMaterial(int ShaderIndex, IReadOnlyList<PckBatch> Batches);

/// <summary>
/// A compiled PS2 mesh (<c>*.mesh.pck</c>): a memory image with absolute pointers, holding VIF packet
/// streams that upload vertex batches to VU1.
/// <code>
/// 0x00 u32 baseAddress   pointer value that corresponds to file offset 0x80
/// 0x04 u32 ?             (0x16)
/// 0x08 u32 ?             (1)
/// 0x0C u32 bodySize      bytes from 0x80 to the end of the last VIF stream
/// 0x80 mesh header:  u32 ?, u32 ?, u16 materialCount, u16 lightSetCount, ptr shaderTable, ptr materialList,
///                    ptr lightSets (city meshes, see LightSets)
/// shaderTable:       materialCount x u16 shader index (into the car's texture/shader list), from +0 (as the city
///                    reader CityMaterials.MaterialIds; a single-material table reads e.g. `02 00 CD CD`)
/// materialList:      materialCount x { ptr packets, u16 packetCount, pad }   (8 bytes each)
/// packet:            ptr vifStream, u16 quadwords, u16 vertexCount          (16 bytes each)
/// Unused bytes are 0xCD (the build tool's uninitialised memory).
/// </code>
/// Each batch in a VIF stream: UNPACK V4-32 x2 (header: [0]=position scale, [1].x=vertex count),
/// V3-16 positions (x scale), V2-16 UVs (or V2-8 deltas accumulated via STMOD), V4-8 colours
/// (0x80 = 1.0; 4th byte is a per-vertex attribute, not alpha), V3-8 normals, then MSCAL.
/// </summary>
public sealed class PckMesh
{
    /// <summary>UV fixed-point scale. Chosen so UVs land in [0,1] on sampled meshes.</summary>
    public const float UvScale = 1f / 4096f;

    public required IReadOnlyList<PckMaterial> Materials { get; init; }

    /// <summary>
    /// City meshes without a +2 stream (header +0x0A = set count, +0x14 → one pointer per set; FUN_002A9CC8 /
    /// FUN_002A9DF0 / FUN_002AA5E8): baked light per set and material, one colour-table index byte per vertex over the
    /// material's batches. The game draws a 0x79FF88 instance with set 0 (FUN_0024BDA8) and a placement with the set
    /// of its own index, record +0x1C (FUN_00256E30).
    /// </summary>
    public IReadOnlyList<IReadOnlyList<byte[]>> LightSets { get; init; } = [];

    /// <summary>VU offset of the position stream from a city batch header (V3-16, or V3-8 deltas under STMOD 2).</summary>
    private const int CityPositions = 98;

    /// <summary>Reads a standalone *.mesh.pck (mesh header at 0x80).</summary>
    public static PckMesh Read(byte[] data)
    {
        if (data.Length < 0x90) throw new InvalidDataException("Compiled mesh is too short.");
        return ReadAt(data, 0x80);
    }

    /// <summary>
    /// Reads a mesh header at <paramref name="header"/> inside any memory-image file of this family
    /// (standalone parts, or meshes embedded in a car definition vp_*.pck). Pointers rebase via word 0.
    /// </summary>
    public static PckMesh ReadAt(byte[] data, int header) => ReadAt(data, header, U32(data, 0) - 0x80);

    /// <summary>
    /// Reads a mesh header in a memory image whose offset 0 was loaded at <paramref name="addressOfOffsetZero"/>
    /// (for .pck files: word0 - 0x80; for pf05 slots: the slot's load address).
    /// </summary>
    public static PckMesh ReadAt(byte[] data, int header, uint addressOfOffsetZero)
    {
        int Rebase(uint ptr)
        {
            long off = (long)ptr - addressOfOffsetZero;
            if (off < 0 || off >= data.Length) throw new InvalidDataException($"Pointer 0x{ptr:X8} is outside the file.");
            return (int)off;
        }

        // u16 material count; the upper half counts the light sets (most city meshes).
        int materialCount = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(header + 0x08));
        int shaderTable = Rebase(U32(data, header + 0x0C));   // materialCount x u16 shader index
        int materialList = Rebase(U32(data, header + 0x10));  // materialCount x { ptr packets, u16 packetCount, pad }
        var materials = new List<PckMaterial>(materialCount);
        for (int m = 0; m < materialCount; m++)
        {
            int shader = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(shaderTable + m * 2));
            int entry = materialList + m * 8;
            int packets = Rebase(U32(data, entry));
            int packetCount = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(entry + 4));
            var batches = new List<PckBatch>();
            if (IsBatchHeader(U32(data, packets)))
            {
                // Direct form (common in city meshes): the material entry is itself the packet record,
                // pointing straight at the VIF stream; its u16 field is the stream length in quadwords.
                ReadVif(data, packets, Math.Min(data.Length, packets + packetCount * 16), batches);
            }
            else for (int p = 0; p < packetCount; p++)
            {
                // Packet records are 8 bytes { ptr VIF stream, u16 qwc, u16 vertex count } (cars pad a lone record
                // to 16 with 0xCD fill). Stop at a slot that is not a pointer to a batch.
                int pk = packets + p * 8;
                uint target = U32(data, pk);
                long targetOff = (long)target - addressOfOffsetZero;
                if (targetOff < 0 || targetOff + 4 > data.Length || !IsBatchHeader(U32(data, (int)targetOff))) break;
                int vif = Rebase(target);
                int qwc = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(pk + 4));
                ReadVif(data, vif, Math.Min(data.Length, vif + qwc * 16), batches);
            }
            materials.Add(new PckMaterial(shader, batches));
        }
        return new PckMesh { Materials = materials, LightSets = ReadLightSets(data, header, addressOfOffsetZero, materials) };
    }

    /// <summary>
    /// The light sets of <see cref="LightSets"/>: set → materialCount × { ptr sizes, ptr streams }, where sizes is
    /// { u32 packetCount, packetCount × u32 vertexCount } and streams is packetCount × ptr bytes (the compiler
    /// FUN_002AA728 writes them so). A table that does not fit the geometry is not a light set: none are returned.
    /// </summary>
    private static List<IReadOnlyList<byte[]>> ReadLightSets(byte[] data, int header, uint addressOfOffsetZero, List<PckMaterial> materials)
    {
        int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(header + 0x0A));
        var sets = new List<IReadOnlyList<byte[]>>(count);
        bool At(uint ptr, long size, out int offset)
        {
            long o = (long)ptr - addressOfOffsetZero;
            offset = (int)o;
            return o >= 0 && o + size <= data.Length;
        }
        if (count == 0 || header + 0x18 > data.Length || !At(U32(data, header + 0x14), 4L * count, out int table)) return [];
        for (int s = 0; s < count; s++)
        {
            if (!At(U32(data, table + 4 * s), 8L * materials.Count, out int set)) return [];
            var perMaterial = new List<byte[]>(materials.Count);
            for (int m = 0; m < materials.Count; m++)
            {
                if (!At(U32(data, set + 8 * m), 4, out int sizes)) return [];
                uint packets = U32(data, sizes);
                if (!At(U32(data, set + 8 * m), 4 + 4L * packets, out _) || !At(U32(data, set + 8 * m + 4), 4L * packets, out int streams)) return [];
                var bytes = new List<byte>();
                for (int p = 0; p < packets; p++)
                {
                    uint n = U32(data, sizes + 4 + 4 * p);
                    if (!At(U32(data, streams + 4 * p), n, out int stream)) return [];
                    bytes.AddRange(data.AsSpan(stream, (int)n));
                }
                if (bytes.Count != materials[m].Batches.Sum(b => b.Positions.Length)) return [];
                perMaterial.Add([.. bytes]);
            }
            sets.Add(perMaterial);
        }
        return sets;
    }

    private static void ReadVif(byte[] d, int pos, int end, List<PckBatch> batches)
    {
        float scale = 1f;
        Vector3[] positions = [];
        Vector2[] uvs = [];
        Vector4[] colours = [];
        Vector3[] normals = [];
        byte[] flags = [];
        bool[] adc = [];
        bool[] uvAdc = [];
        byte[] light = [];            // city +2 W: colour table index
        Vector2[] uvs2 = [];          // V4-16 second pair (city)
        int headerAddr = 0;           // VU address of the batch header; per-vertex streams sit at fixed offsets from it
        bool cityLayout = false;      // city batch (S-32 header at 0x9E / 0x1C5): +2 light, +50 UVs, +98 positions
        int mode = 0;              // STMOD: 0 normal, 1 offset, 2 difference (accumulate)
        Span<int> row = stackalloc int[4];
        int cl = 1, wl = 1;           // STCYCL: when WL > CL, only CL of every WL vectors come from data
        uint mask = 0;                // STMASK: 2 bits per (cycle row, component); 1 = use row register
        var vu = new CityVu();        // the batch as it lands in VU memory (city batches are read back from it)

        while (pos + 4 <= end)
        {
            uint w = U32(d, pos);
            int cmd = (int)(w >> 24) & 0x7F;
            int num = (int)(w >> 16) & 0xFF;
            pos += 4;

            if ((cmd & 0x60) == 0x60)
            {
                int n = num == 0 ? 256 : num;          // vectors written to VU memory
                bool masked = (cmd & 0x10) != 0;
                cmd &= 0x6F;                            // strip the mask bit for format dispatch
                int vn = ((cmd >> 2) & 3) + 1, vl = cmd & 3;
                // Filling write (WL > CL): only CL of every WL written vectors are read from the stream.
                int dataVectors = wl > cl ? (n / wl) * cl + Math.Min(n % wl, cl) : n;
                int rawSize = vl == 3 ? dataVectors * 2 : dataVectors * vn * (vl switch { 0 => 4, 1 => 2, _ => 1 });
                int size = (rawSize + 3) & ~3;
                if (pos + size > d.Length) throw new InvalidDataException("VIF unpack runs past the end of the mesh.");
                var s = d.AsSpan(pos, size);
                vu.Unpack(w, n, vn, vl, masked, s, cl, wl, mask, mode, row);

                if (dataVectors != n || masked)
                {
                    // Only seen for constant per-batch colours: expand using the row register.
                    if (cmd == 0x6E)
                    {
                        colours = new Vector4[n];
                        flags = new byte[n];
                        var rgba = new int[4];
                        for (int i = 0; i < n; i++)
                        {
                            int src = Math.Min(i % wl, cl - 1) + (i / wl) * cl;
                            for (int k = 0; k < 4; k++)
                            {
                                uint bits = (mask >> (Math.Min(i % wl, 3) * 8 + k * 2)) & 3;
                                rgba[k] = masked && bits == 1 ? row[k] : (src < dataVectors ? s[src * 4 + k] : row[k]);
                            }
                            colours[i] = new Vector4(rgba[0], rgba[1], rgba[2], 128) / 128f;
                            flags[i] = (byte)rgba[3];
                        }
                    }
                    pos += size;
                    continue;
                }

                switch (cmd)
                {
                    case 0x6C when n >= 1: // V4-32 header (car parts, tyres)
                    case 0x60 when n >= 1: // S-32 header (rims, city): [scale, ...]
                        scale = BitConverter.ToSingle(s);
                        headerAddr = (int)(w & 0x3FF);
                        cityLayout = cmd == 0x60 && headerAddr is 0x9E or 0x1C5;
                        break;
                    case 0x69: // V3-16 positions
                        positions = new Vector3[n];
                        for (int i = 0; i < n; i++)
                            positions[i] = new Vector3(S16(s, i * 6), S16(s, i * 6 + 2), S16(s, i * 6 + 4)) * scale;
                        break;
                    case 0x65: // V2-16 UVs; in batches without normals (city) bit 0 of U is the ADC flag, as for V4-16
                        uvs = new Vector2[n];
                        uvAdc = new bool[n];
                        for (int i = 0; i < n; i++)
                        {
                            short u = S16(s, i * 4);
                            uvAdc[i] = (u & 1) != 0;
                            uvs[i] = new Vector2(u & ~1, S16(s, i * 4 + 2)) * UvScale;
                        }
                        break;
                    case 0x6D: // V4-16 (city): UV + second UV set; ADC = bit 0 of U (verified on a two-strip batch)
                        uvs = new Vector2[n];
                        uvs2 = new Vector2[n];
                        uvAdc = new bool[n];
                        for (int i = 0; i < n; i++)
                        {
                            short u = S16(s, i * 8);
                            uvAdc[i] = (u & 1) != 0;
                            uvs[i] = new Vector2(u & ~1, S16(s, i * 8 + 2)) * UvScale;
                            uvs2[i] = new Vector2(S16(s, i * 8 + 4), S16(s, i * 8 + 6)) * UvScale;
                        }
                        break;
                    case 0x66: // V2-8 UVs, usually delta-coded with STMOD 2
                        uvs = new Vector2[n];
                        for (int i = 0; i < n; i++)
                        {
                            int u = (sbyte)s[i * 2], v = (sbyte)s[i * 2 + 1];
                            if (mode == 2) { row[0] += u; row[1] += v; u = row[0]; v = row[1]; }
                            else if (mode == 1) { u += row[0]; v += row[1]; }
                            uvs[i] = new Vector2(u, v) * UvScale;
                        }
                        break;
                    case 0x6E when ((int)(w & 0x3FF) - headerAddr) is 2: // V4-8 at offset 2 (city): normal/light data; ADC = bit 0 of X
                        normals = new Vector3[n];
                        adc = new bool[n];
                        light = new byte[n];
                        for (int i = 0; i < n; i++)
                        {
                            sbyte x = (sbyte)s[i * 4];
                            adc[i] = (x & 1) != 0;
                            normals[i] = Vector3.Normalize(new Vector3(x & ~1, (sbyte)s[i * 4 + 1], (sbyte)s[i * 4 + 2]) + new Vector3(1e-6f));
                            light[i] = s[i * 4 + 3];
                        }
                        break;
                    case 0x6E: // V4-8 colours (+ attribute byte)
                        colours = new Vector4[n];
                        flags = new byte[n];
                        for (int i = 0; i < n; i++)
                        {
                            colours[i] = new Vector4(s[i * 4], s[i * 4 + 1], s[i * 4 + 2], 128) / 128f;
                            flags[i] = s[i * 4 + 3];
                        }
                        break;
                    case 0x6A when mode == 2 && cityLayout && ((int)(w & 0x3FF) - headerAddr) is >= CityPositions and < CityPositions + 48:
                    {
                        // City V3-8 positions, delta-coded: STROW holds the first vertex, STMOD 2 adds each signed
                        // byte triple to the row and writes the row (VIF "difference" mode); possibly in several
                        // chunks, each at its own VU address. Units as for V3-16 positions (× the header scale).
                        int at = (int)(w & 0x3FF) - headerAddr - CityPositions;
                        if (positions.Length < at + n) Array.Resize(ref positions, at + n);
                        for (int i = 0; i < n; i++)
                        {
                            row[0] += (sbyte)s[i * 3]; row[1] += (sbyte)s[i * 3 + 1]; row[2] += (sbyte)s[i * 3 + 2];
                            positions[at + i] = new Vector3(row[0], row[1], row[2]) * scale;
                        }
                        break;
                    }
                    case 0x6A: // V3-8 normals; the low bit of X is the strip ADC flag (VU1 program: mtir/iand 1 -> W bit 15)
                        normals = new Vector3[n];
                        adc = new bool[n];
                        for (int i = 0; i < n; i++)
                        {
                            sbyte x = (sbyte)s[i * 3];
                            adc[i] = (x & 1) != 0;
                            normals[i] = Vector3.Normalize(new Vector3(x & ~1, (sbyte)s[i * 3 + 1], (sbyte)s[i * 3 + 2]) + new Vector3(1e-6f));
                        }
                        break;
                }
                pos += size;
                continue;
            }

            switch (cmd)
            {
                case 0x05: mode = (int)(w & 3); break;             // STMOD
                case 0x01:                                          // STCYCL
                    cl = (int)(w & 0xFF); wl = (int)((w >> 8) & 0xFF);
                    if (cl == 0) cl = 1;
                    if (wl == 0) wl = 1;
                    break;
                case 0x30:                                          // STROW
                    for (int i = 0; i < 4; i++) row[i] = (int)U32(d, pos + i * 4);
                    pos += 16; break;
                case 0x31: pos += 16; break;                        // STCOL
                case 0x20: mask = U32(d, pos); pos += 4; break;     // STMASK
                case 0x4A: pos += (num == 0 ? 256 : num) * 8; break; // MPG
                case 0x50 or 0x51: pos += (int)((w & 0xFFFF) == 0 ? 65536 : w & 0xFFFF) * 16; break;
                case 0x14 or 0x15 or 0x17:                          // MSCAL/MSCALF/MSCNT: batch complete
                    if (vu.Batch() is { } city) batches.Add(city);
                    else if (positions.Length > 0)
                    {
                        int n = positions.Length;
                        batches.Add(new PckBatch(positions,
                            uvs.Length == n ? uvs : new Vector2[n],
                            colours.Length == n ? colours : Enumerable.Repeat(Vector4.One, n).ToArray(),
                            normals.Length == n ? normals : Enumerable.Repeat(Vector3.UnitY, n).ToArray(),
                            flags.Length == n ? flags : new byte[n],
                            // ADC: from the normal (cars) or +2 vector (city); else from bit 0 of U (city V2-16/V4-16 UVs).
                            // Every strip starts with two ADC vertices, so a UV flag stream must begin with a pair.
                            adc.Length == n ? adc : uvAdc.Length == n && n >= 2 && uvAdc[0] && uvAdc[1] ? uvAdc : new bool[n],
                            uvs2.Length == n ? uvs2 : null) { Light = light.Length == n ? light : null });
                    }
                    vu.Clear();
                    uvs2 = [];
                    light = [];
                    positions = []; uvs = []; colours = []; normals = []; flags = []; adc = []; uvAdc = [];
                    break;
                case 0x00 or 0x02 or 0x03 or 0x04 or 0x06 or 0x07 or 0x10 or 0x11 or 0x13:
                    break;
                default:
                    throw new InvalidDataException($"Unknown VIF command 0x{cmd:X2} at 0x{pos - 4:X}.");
            }
        }
    }

    /// <summary>
    /// The VU memory a VIF stream fills, for the city batches (S-32 header, +2 normal and light index, +50 UVs, +98
    /// positions). The mesh compiler packs each stream whichever way is smallest (FUN_002AAC28): 16-bit, 8-bit, or runs
    /// of signed 8-bit deltas (STMOD 2 from a STROW start) broken by single 16-bit vectors, each at its own address, and
    /// a colour index all vertices share through the mask (STMASK 0x40404040, W from STROW); so the batch is read back
    /// from what the writes leave rather than from one packing of it.
    /// </summary>
    private sealed class CityVu
    {
        private const int Light = 2, Uvs = 50, End = Uvs + 48;

        private readonly int[] _memory = new int[1024 * 4];
        private int _header = -1;
        private bool _positions, _light, _secondUvs, _standard;

        public void Clear()
        {
            _header = -1;
            _positions = _light = _secondUvs = _standard = false;
        }

        /// <summary>One UNPACK: <paramref name="n"/> written vectors of <paramref name="vn"/> components. The row
        /// register is read here and left for the caller's own decoding (STMOD 2 accumulates on a copy).</summary>
        public void Unpack(uint word, int n, int vn, int vl, bool masked, ReadOnlySpan<byte> s, int cl, int wl, uint mask, int mode, ReadOnlySpan<int> rowRegister)
        {
            int address = (int)(word & 0x3FF);
            bool unsigned = (word & 0x4000) != 0;
            if (vl == 3) return;                    // V4-5 is not used by meshes
            if (_header < 0)
            {
                if (vn != 1 || vl != 0 || n != 2) return;
                _header = address;
            }
            int at = address - _header;
            if (at == CityPositions) _positions = true;
            else if (at == 86) _standard = true;    // the 42-vertex layout shares the second buffer's header address
            if (at == Light) _light = true;
            if (at is >= Uvs and < End && vn == 4) _secondUvs = true;

            Span<int> row = stackalloc int[4];
            rowRegister.CopyTo(row);
            int bytes = 4 >> vl, source = 0;
            for (int i = 0; i < n; i++)
            {
                int cycle = i % wl;
                // Filling (WL > CL) takes no data past CL; skipping (CL > WL) leaves gaps in memory.
                bool data = wl <= cl || cycle < cl;
                int target = ((wl <= cl ? address + i / wl * cl + cycle : address + i) & 0x3FF) * 4;
                for (int c = 0; c < 4; c++)
                {
                    uint field = masked ? mask >> (Math.Min(cycle, 3) * 8 + c * 2) & 3 : 0;
                    if (field == 1) { _memory[target + c] = row[c]; continue; }
                    if (field != 0 || !data) continue;
                    // S repeats its one value, V2 its pair; V3 leaves W to whatever follows it (not read here).
                    int component = vn == 1 ? 0 : vn == 2 ? c & 1 : c;
                    if (component >= vn) continue;
                    int o = source + component * bytes;
                    int value = vl switch
                    {
                        0 => BinaryPrimitives.ReadInt32LittleEndian(s[o..]),
                        1 => unsigned ? BinaryPrimitives.ReadUInt16LittleEndian(s[o..]) : BinaryPrimitives.ReadInt16LittleEndian(s[o..]),
                        _ => unsigned ? s[o] : (sbyte)s[o],
                    };
                    if (mode == 1) value += row[c];
                    else if (mode == 2) value = row[c] += value;
                    _memory[target + c] = value;
                }
                if (data) source += vn * bytes;
            }
        }

        /// <summary>The finished batch, or null when it is not a city batch.</summary>
        public PckBatch? Batch()
        {
            if (_header < 0 || !_positions || _standard) return null;
            int Read(int offset, int component) => _memory[((_header + offset) & 0x3FF) * 4 + component];
            float scale = BitConverter.Int32BitsToSingle(Read(0, 0));
            int n = Read(1, 0) & 0x7FFF;
            if (n is < 3 or > 48) return null;
            var positions = new Vector3[n];
            var uvs = new Vector2[n];
            var uvs2 = _secondUvs ? new Vector2[n] : null;
            var normals = new Vector3[n];
            var adc = new bool[n];
            var light = _light ? new byte[n] : null;
            for (int i = 0; i < n; i++)
            {
                positions[i] = new Vector3(Read(CityPositions + i, 0), Read(CityPositions + i, 1), Read(CityPositions + i, 2)) * scale;
                int u = Read(Uvs + i, 0);
                uvs[i] = new Vector2(u & ~1, Read(Uvs + i, 1)) * UvScale;
                if (uvs2 is not null) uvs2[i] = new Vector2(Read(Uvs + i, 2), Read(Uvs + i, 3)) * UvScale;
                // The strip flag is bit 0 of the normal's X, or of U in a batch without the +2 stream.
                int x = _light ? Read(Light + i, 0) : 0;
                adc[i] = ((_light ? x : u) & 1) != 0;
                normals[i] = _light ? Vector3.Normalize(new Vector3(x & ~1, Read(Light + i, 1), Read(Light + i, 2)) + new Vector3(1e-6f)) : Vector3.UnitY;
                if (light is not null) light[i] = (byte)Read(Light + i, 3);
            }
            return new PckBatch(positions, uvs, Enumerable.Repeat(Vector4.One, n).ToArray(), normals, new byte[n], adc, uvs2) { Light = light };
        }
    }

    /// <summary>
    /// Finds mesh headers embedded in a memory-image file (e.g. the body meshes inside vp_*.pck):
    /// headers whose material list entries all point at packet records that point at VIF batch streams.
    /// </summary>
    public static IReadOnlyList<int> FindEmbedded(byte[] data) =>
        data.Length < 0x90 ? [] : FindEmbedded(data, U32(data, 0) - 0x80);

    /// <summary>As <see cref="FindEmbedded(byte[])"/>, for an image whose offset 0 is at <paramref name="addressOfOffsetZero"/>.</summary>
    public static IReadOnlyList<int> FindEmbedded(byte[] data, uint addressOfOffsetZero)
    {
        bool Valid(uint p) => p >= addressOfOffsetZero && p - addressOfOffsetZero < (uint)data.Length - 8;
        int Reb(uint p) => (int)(p - addressOfOffsetZero);

        // Batch streams start with UNPACK V4-32 x2 to VU address 0x98 or 0x1C5.
        var streams = new HashSet<int>();
        for (int o = 0; o + 4 <= data.Length; o += 4)
        {
            uint w = U32(data, o);
            if (IsBatchHeader(w)) streams.Add(o);
        }
        // Packet records point at streams; material entries point at packet records or (direct form) at streams.
        var packetRecords = new HashSet<int>(streams);
        for (int o = 0; o + 4 <= data.Length; o += 4)
            if (Valid(U32(data, o)) && streams.Contains(Reb(U32(data, o)))) packetRecords.Add(o);

        var headers = new List<int>();
        for (int o = 0; o + 0x14 <= data.Length; o += 4)
        {
            uint count = U32(data, o + 8) & 0xFFFF; // u16 count + u16 flag
            if (count is < 1 or > 64) continue;
            uint shaderTable = U32(data, o + 0xC), list = U32(data, o + 0x10);
            if (!Valid(shaderTable) || !Valid(list)) continue;
            int l = Reb(list);
            if (l + 8 * count > data.Length) continue;
            bool ok = true;
            for (int k = 0; k < count && ok; k++)
                ok = Valid(U32(data, l + 8 * k)) && packetRecords.Contains(Reb(U32(data, l + 8 * k)));
            if (ok) headers.Add(o);
        }
        return headers;
    }

    /// <summary>Converts to the shared <see cref="Mesh"/> shape (one material per shader slot, strips expanded).</summary>
    /// <param name="colourTable">The city colour table (256 entries, PS2 units where 1 = 0x80): batches with a
    /// +2 light index take table[index] as their vertex colour, as VU programs 0 / 14 do (896 + W × mem 42 = 128).</param>
    /// <param name="lightSet">The baked light set to draw with (<see cref="LightSets"/>), for meshes that have them.</param>
    public Mesh ToMesh(IReadOnlyList<Vector4>? colourTable = null, int lightSet = 0)
    {
        var lights = colourTable is not null && lightSet >= 0 && lightSet < LightSets.Count ? LightSets[lightSet] : null;
        var vertices = new List<MeshVertex>();
        var materials = new List<MeshMaterial>();
        for (int k = 0; k < Materials.Count; k++)
        {
            var mat = Materials[k];
            var tris = new List<int>();
            int vertexOfMaterial = 0;
            foreach (var batch in mat.Batches)
            {
                int start = vertices.Count, lightStart = vertexOfMaterial;
                vertexOfMaterial += batch.Positions.Length;
                for (int i = 0; i < batch.Positions.Length; i++)
                    vertices.Add(new MeshVertex(batch.Positions[i], batch.Normals[i],
                        lights is not null ? colourTable![lights[k][lightStart + i]]
                            : colourTable is not null && batch.Light is { } light ? colourTable[light[i]] : batch.Colours[i],
                        batch.Uvs[i], batch.Uvs2?[i] ?? batch.Uvs[i],
                        batch.Light is null && batch.Flags.Length == batch.Positions.Length
                            ? new Vector4(MathF.Round(batch.Colours[i].X * 128), MathF.Round(batch.Colours[i].Y * 128), MathF.Round(batch.Colours[i].Z * 128), batch.Flags[i])
                            : default));
                foreach (var (a, b, c) in StripTriangles(batch))
                    tris.AddRange([start + a, start + b, start + c]);
            }
            materials.Add(new MeshMaterial($"#{mat.ShaderIndex}", mat.ShaderIndex, [.. tris]));
        }
        return new Mesh { Vertices = vertices, Materials = materials };
    }

    /// <summary>
    /// Triangle indices for a batch, as the GS draws it: a strip where a vertex with the ADC flag does not
    /// complete a triangle. Each strip starts with two ADC vertices. Degenerate triangles (repeated positions used to
    /// turn strips) are skipped. Winding (R-08): the mesh programs' back-face cull keeps the triangle ending at batch
    /// vertex i when it is counter-clockwise on screen for even i and clockwise for odd i (vu1.md "Back-face cull":
    /// the parity runs from the batch start, not the strip's), so odd triangles are emitted swapped and every front
    /// face is counter-clockwise (glTF): a strip that starts at an odd vertex keeps the game's faces.
    /// </summary>
    public static IEnumerable<(int A, int B, int C)> StripTriangles(PckBatch batch)
    {
        var p = batch.Positions;
        var adc = batch.Adc;
        int start = 0;
        for (int i = 0; i < p.Length; i++)
        {
            if (adc[i])
            {
                if (i == 0 || !adc[i - 1]) start = i; // first vertex of a new strip
                continue;
            }
            if (i - start < 2) continue;
            var (a, b, c) = (i & 1) == 0 ? (i - 2, i - 1, i) : (i - 1, i - 2, i);
            if (p[a] == p[b] || p[b] == p[c] || p[a] == p[c]) continue;
            yield return (a, b, c);
        }
    }

    /// <summary>
    /// First word of a VU batch: cars/tyres UNPACK V4-32 x2, rims S-32 x2 (VU 0x98/0x1C5); city S-32 unsigned
    /// (VU 0x9E/0x1C5).
    /// </summary>
    public static bool IsBatchHeader(uint w) =>
        w is 0x6C020098 or 0x6C0201C5 or 0x60020098 or 0x600201C5 or 0x6002409E or 0x600241C5;

    private static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
    private static short S16(ReadOnlySpan<byte> s, int o) => BinaryPrimitives.ReadInt16LittleEndian(s[o..]);
}

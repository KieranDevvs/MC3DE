using System.Buffers.Binary;

namespace MC3DE.Formats.Models;

/// <summary>
/// Helpers for the car definition (vp_x.pck): a serialised C++ object graph. Each object starts with its
/// vtable address in the game's memory (0x007xxxxx), which identifies its type. See docs/formats/car-definition.md.
/// </summary>
/// <summary>A car skeleton bone: name, parent index (−1 = root), offset from the parent, Euler rotation (radians) and
/// the stored +0x00 position (the sum of the offsets down its chain). The game's bone tags (`drop_shadow`, `whl_l0`,
/// `glow_…`) use index = bone + 1.</summary>
public sealed record CarBone(string Name, int Parent, System.Numerics.Vector3 Offset, System.Numerics.Vector3 Rotation, System.Numerics.Vector3 ModelPosition);

/// <summary>
/// The vehicle model object's tables the car update FUN_002FC880 poses bones from (car-definition.md "Other bone
/// writers", R-19). Bone indices are skeleton indices, −1 none; matrices are 12 floats (rows 0..2, then the position).
/// </summary>
/// <param name="Tips">FUN_002FC288: per rear-bumper index n and outlet k (+0x2E94 + 8n + 4k) the bone, its rest
/// position (+0xE8 + 0x18n + 0xCk) and the two corners of its bone data (+0x40 → +0x18 / +0x24; zeros without data,
/// the static 0x708258 / 0x708268).</param>
/// <param name="Blowers">FUN_002FA328: the kit roots +0x2CDC[24].</param>
/// <param name="Valves">The kit valves +0x2D3C[24], with their matrices +0x31C0[24].</param>
/// <param name="Trunk">FUN_002FA600: +0x2D9C.</param>
/// <param name="Popups">FUN_002FBA60: +0x2DD4[4], raised to the angle +0x3640.</param>
/// <param name="Aero">FUN_002FBBB0: +0x2DC0[5], each with its turn +0x36A0 (x, y, z angles), raised position +0x36DC and
/// rest matrix +0x3720.</param>
/// <param name="SideExhausts">FUN_002FC628's side-exhaust bones +0x2F54[24].</param>
public sealed record CarBoneRig(
    IReadOnlyList<(int Bumper, int Outlet, int Bone, float[] Position, float[] Lo, float[] Hi)> Tips,
    int[] Blowers, int[] Valves, float[][] ValveRest, int Trunk, int[] Popups, float PopupAngle,
    IReadOnlyList<(int Index, int Bone, float[] Turn, float[] Position, float[] Matrix)> Aero, int[] SideExhausts)
{
    /// <summary>Render object +0x131: the car setup FUN_002F6BF8 sets it only when the car's name stricmp-equals
    /// `vp_slr_mclaren_04` (FUN_00432850); FUN_002FBBB0 then raises the aero part halfway unless braking.</summary>
    public bool HalfRaise { get; init; }

    /// <summary>The bike draw bones (V-09; −1 none): M+0x2DA0 the neon-shadow bone (FUN_002FC880 sets its world to the
    /// render object's ground frame +0xE0), M+0x2DA4 the fork (the car draw FUN_002FD818: world = the first wheel part's
    /// +0x10) and M+0x2DAC the handlebars (FUN_002FD818: its world turned about its own z by −FUN_002EB110).</summary>
    public int NeonShadow { get; init; } = -1;
    public int Fork { get; init; } = -1;
    public int Handlebars { get; init; } = -1;

    /// <summary>The wheel parts FUN_002DC910 builds (class 0x625438): per wheel record M+0x3824 (front), +0x3844, +0x3828
    /// (rear), +0x3848 in that order, the record's +0x0C bone when ≥ 0, as (record index 0..3, bone).</summary>
    public IReadOnlyList<(int Record, int Bone)> WheelParts { get; init; } = [];
}

public static class CarDefinition
{
    /// <summary>Vtable of the compiled mesh class (embedded mesh headers).</summary>
    public const uint MeshVtable = 0x007A0F98;

    /// <summary>
    /// Finds the car record's three LOD descriptor pointers (rebased to file offsets). They are followed by four
    /// switch distances, the last always 9999.0; found around offset 0x3B80 in every car sampled.
    /// </summary>
    public static int[]? FindLodDescriptors(byte[] data)
    {
        if (data.Length < 0x100) return null;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length;
        for (int o = 0x80; o + 0x20 <= data.Length; o += 16)
        {
            if (BitConverter.ToSingle(data, o + 0x1C) != 9999f) continue;
            uint a = U32(data, o), b = U32(data, o + 4), c = U32(data, o + 8);
            if (Valid(a) && Valid(b) && Valid(c))
                return [(int)(a - baseAddr + 0x80), (int)(b - baseAddr + 0x80), (int)(c - baseAddr + 0x80)];
        }
        return null;
    }

    /// <summary>
    /// The car's skeleton (car-definition.md "Skeleton"): the compiled type record's +0x68 (lodgroup L + 0x58) points
    /// at { u16 bones, u16, u16, u16, ptr bones } with 0x44-byte bones: +0x00 vec3 the sum of the offsets down the
    /// chain (rotations not applied), +0x0C
    /// name, +0x1C parent bone (null for the root), +0x20 vec3 offset from the parent, +0x2C vec3 Euler rotation
    /// (radians; matrix as FUN_00240040), +0x38 u16 index. The pose init FUN_0058E740 reads +0x20 / +0x2C / +0x1C.
    /// </summary>
    public static IReadOnlyList<CarBone>? ReadSkeleton(byte[] data)
    {
        if (FindLodDescriptors(data) is null) return null;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        // The lodgroup L is the 16-byte-aligned block FindLodDescriptors matched; repeat its scan to get L itself.
        int lod = -1;
        for (int o = 0x80; o + 0x20 <= data.Length; o += 16)
            if (BitConverter.ToSingle(data, o + 0x1C) == 9999f && Valid(U32(data, o)) && Valid(U32(data, o + 4)) && Valid(U32(data, o + 8))) { lod = o; break; }
        if (lod < 0 || lod + 0x5C > data.Length || !Valid(U32(data, lod + 0x58))) return null;
        int skel = Reb(U32(data, lod + 0x58));
        int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(skel));
        if (count is < 1 or > 1024 || !Valid(U32(data, skel + 8))) return null;
        int first = Reb(U32(data, skel + 8));
        if (first + count * 0x44 > data.Length) return null;
        System.Numerics.Vector3 V(int o) => new(BitConverter.ToSingle(data, o), BitConverter.ToSingle(data, o + 4), BitConverter.ToSingle(data, o + 8));
        var bones = new List<CarBone>(count);
        for (int i = 0; i < count; i++)
        {
            int b = first + i * 0x44;
            if (BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(b + 0x38)) != i) return null;
            string name = "";
            if (Valid(U32(data, b + 0x0C)))
            {
                int n = Reb(U32(data, b + 0x0C)), end = Array.IndexOf(data, (byte)0, n);
                if (end > n) name = System.Text.Encoding.ASCII.GetString(data, n, end - n);
            }
            int parent = -1;
            uint pp = U32(data, b + 0x1C);
            if (pp != 0 && Valid(pp)) parent = (Reb(pp) - first) / 0x44;
            bones.Add(new CarBone(name, parent, V(b + 0x20), V(b + 0x2C), V(b)));
        }
        return bones;
    }

    /// <summary>
    /// The rotation FUN_00240040 builds from Euler angles (x, y, z), as row vectors (v' = v · M): rows
    /// (cy·cz, cy·sz, −sy), (sx·sy·cz − cx·sz, sx·sy·sz + cx·cz, sx·cy), (cx·sy·cz + sx·sz, cx·sy·sz − sx·cz, cx·cy).
    /// </summary>
    public static System.Numerics.Matrix4x4 EulerMatrix(System.Numerics.Vector3 e)
    {
        float sx = MathF.Sin(e.X), cx = MathF.Cos(e.X), sy = MathF.Sin(e.Y), cy = MathF.Cos(e.Y), sz = MathF.Sin(e.Z), cz = MathF.Cos(e.Z);
        return new System.Numerics.Matrix4x4(
            cy * cz, cy * sz, -sy, 0,
            sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy, 0,
            cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy, 0,
            0, 0, 0, 1);
    }

    /// <summary>
    /// The car's LOD switch distances: the vehicle model object (root +0x88) +0x3878, four floats (350Z 30, 50, 100,
    /// 110). The car draw FUN_002FD818 writes them into the lodgroup each frame (car-definition.md "LOD selection"),
    /// replacing the distances stored in the lodgroup itself.
    /// </summary>
    public static float[]? ReadLodDistances(byte[] data)
    {
        if (data.Length < 0x90) return null;
        uint baseAddr = U32(data, 0), p = U32(data, 0x88);
        long m = (long)p - baseAddr + 0x80;
        if (p < baseAddr || m < 0x80 || m + 0x3888 > data.Length) return null;
        var d = Enumerable.Range(0, 4).Select(i => BitConverter.ToSingle(data, (int)m + 0x3878 + 4 * i)).ToArray();
        return d.All(v => float.IsFinite(v) && v > 0) ? d : null;
    }

    /// <summary>The lodgroup's bounding sphere: centre (L +0x30, x y z) and radius (L +0x3C).</summary>
    public static float[]? ReadLodSphere(byte[] data)
    {
        if (LodGroupOffset(data) is not { } l || l + 0x40 > data.Length) return null;
        var v = Enumerable.Range(0, 4).Select(i => BitConverter.ToSingle(data, l + 0x30 + 4 * i)).ToArray();
        return v.All(float.IsFinite) ? v : null;
    }

    /// <summary>The meshes (header offset, bone) of LOD descriptor `level` (0 high, 1 med, 2 low).</summary>
    public static IReadOnlyList<(int Header, int Bone)> LodMeshes(byte[] data, int level)
    {
        var result = new List<(int, int)>();
        if (FindLodDescriptors(data) is not { } lods || level < 0 || level >= lods.Length) return result;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        int d = lods[level];
        if (d + 20 > data.Length || !Valid(U32(data, d + 8)) || !Valid(U32(data, d + 16))) return result;
        int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(d + 2));
        int meshes = Reb(U32(data, d + 8)), bones = Reb(U32(data, d + 16));
        for (int i = 0; i < count && meshes + 4 * i + 4 <= data.Length && bones + 4 * i + 4 <= data.Length; i++)
        {
            uint m = U32(data, meshes + 4 * i);
            if (!Valid(m)) break;
            result.Add((Reb(m), (int)U32(data, bones + 4 * i)));
        }
        return result;
    }

    /// <summary>The lodgroup L: the block FindLodDescriptors matches (three descriptor pointers, 9999 at +0x1C).</summary>
    private static int? LodGroupOffset(byte[] data)
    {
        if (data.Length < 0x100) return null;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length;
        for (int o = 0x80; o + 0x20 <= data.Length; o += 16)
            if (BitConverter.ToSingle(data, o + 0x1C) == 9999f && Valid(U32(data, o)) && Valid(U32(data, o + 4)) && Valid(U32(data, o + 8)))
                return o;
        return null;
    }

    /// <summary>
    /// The placement shift FUN_0051B618 applies along the car's rotated local z: <c>obj+0x1C × 0.5 − obj+0x28</c>,
    /// with obj = *(root+0xC) (root = file offset 0x80). That object is a box: min at +0x08, max at +0x14 and a
    /// centre at +0x20, so this is max.z / 2 − centre.z (350Z: 2.130 / 2 − 0.061 = 1.004 m).
    /// </summary>
    public static float? ReadSpawnShift(byte[] data)
    {
        if (data.Length < 0x90) return null;
        uint baseAddr = U32(data, 0), p = U32(data, 0x8C);
        if (p < baseAddr) return null;
        long o = (long)p - baseAddr + 0x80;
        if (o + 0x2C > data.Length) return null;
        float v = BitConverter.ToSingle(data, (int)o + 0x1C) * 0.5f - BitConverter.ToSingle(data, (int)o + 0x28);
        return float.IsFinite(v) ? v : null;
    }

    /// <summary>
    /// The driving-rumble values the player update reads each frame (0x516470..0x516564): the object at root +0x30
    /// (root = file offset 0x80; owner +0x4C is the pack root, 0x50BC2C), floats +0x0C scale, +0x10 low and +0x14 high
    /// fraction of the top speed (350Z 1.0, 0.8, 0.9). Null when absent.
    /// </summary>
    public static float[]? ReadDrivingRumble(byte[] data)
    {
        if (data.Length < 0xB4) return null;
        uint baseAddr = U32(data, 0), p = U32(data, 0xB0);
        if (p < baseAddr) return null;
        long o = (long)p - baseAddr + 0x80;
        if (o + 0x18 > data.Length) return null;
        var v = new[] { BitConverter.ToSingle(data, (int)o + 0x0C), BitConverter.ToSingle(data, (int)o + 0x10), BitConverter.ToSingle(data, (int)o + 0x14) };
        return v.All(float.IsFinite) ? v : null;
    }

    /// <summary>
    /// The impact camera shake of the car's vehCamShake (root +0x30; field registration FUN_002E3F30):
    /// ImpactShakeDurationMin +0x1C, ImpactShakeAmplitudeMin +0x18, ImpactShakeDurationMax +0x24,
    /// ImpactShakeAmplitudeMax +0x20, returned as [durationMin, amplitudeMin, durationMax, amplitudeMax] (the jolt of
    /// the contact callback FUN_002D2CC8, damage.md "Jolt"). Null when absent.
    /// </summary>
    public static float[]? ReadImpactShake(byte[] data)
    {
        if (data.Length < 0xB4) return null;
        uint baseAddr = U32(data, 0), p = U32(data, 0xB0);
        if (p < baseAddr) return null;
        long o = (long)p - baseAddr + 0x80;
        if (o + 0x28 > data.Length) return null;
        var v = new[] { BitConverter.ToSingle(data, (int)o + 0x1C), BitConverter.ToSingle(data, (int)o + 0x18), BitConverter.ToSingle(data, (int)o + 0x24), BitConverter.ToSingle(data, (int)o + 0x20) };
        return v.All(float.IsFinite) ? v : null;
    }

    /// <summary>
    /// Wheel centres in car space (metres), from the named records "axle0".."axle3" (left front, right front,
    /// left rear, right rear; car faces -Z, left is -X). Each record's position is the three floats stored
    /// 12 bytes before the record's name pointer. Returns fewer entries for bikes or if not found.
    /// </summary>
    public static IReadOnlyList<System.Numerics.Vector3> FindWheelPositions(byte[] data)
    {
        if (data.Length < 0x100) return [];
        uint baseAddr = U32(data, 0);
        var result = new List<System.Numerics.Vector3>();
        for (int k = 0; k < 4; k++)
        {
            byte[] name = System.Text.Encoding.ASCII.GetBytes($"axle{k}\0");
            int at = data.AsSpan().IndexOf(name);
            if (at < 0) break;
            uint ptr = (uint)(at - 0x80) + baseAddr;
            int found = -1;
            for (int o = 0x80 + 12; o + 4 <= data.Length; o += 4)
                if (U32(data, o) == ptr) { found = o; break; }
            if (found < 0) break;
            var p = new System.Numerics.Vector3(
                BitConverter.ToSingle(data, found - 12), BitConverter.ToSingle(data, found - 8), BitConverter.ToSingle(data, found - 4));
            if (!float.IsFinite(p.X) || p.Length() > 5) break;
            result.Add(p);
        }
        if (result.Count == 4) return result;
        var bike = FindBikeWheels(data);
        return bike.Count == 2 ? bike : FindWheelBlock(data);
    }

    /// <summary>
    /// A two-wheeler's wheel centres (front, rear), as the wheel creation FUN_002DC5B8 takes them: the vehicle model
    /// object M (pack root +0x08) holds the wheel count at +0x3814 (2 on the two-wheelers) and the wheel records at
    /// +0x3824 (whl0, the front) and +0x3828 (whl2, the rear), each record's +0x10..+0x18 the centre copied to the
    /// wheel's +0xF0 (and +0x14 its +0x10C). The bikes' skeletons hold only `whl_l0` / `whl_l1` (the left array of
    /// FUN_0021F988, no `whl_r0`), so the game builds two wheels. The records' own names differ per model
    /// (`whl_front`, `wheel_front`, `whl0`, …), so they are not looked up by name. Empty when the model is not a
    /// two-wheeler.
    /// </summary>
    public static IReadOnlyList<System.Numerics.Vector3> FindBikeWheels(byte[] data)
    {
        if (data.Length < 0x100 || data.AsSpan().IndexOf("whl_r0\0"u8) >= 0) return [];
        uint baseAddr = U32(data, 0);
        long Off(uint ptr) => (long)ptr - baseAddr + 0x80;
        long m = Off(U32(data, 0x88));
        if (m < 0x80 || m + 0x382C > data.Length || U32(data, (int)m + 0x3814) != 2) return [];
        var result = new List<System.Numerics.Vector3>();
        foreach (int slot in new[] { 0x3824, 0x3828 })
        {
            long o = Off(U32(data, (int)m + slot));
            if (o < 0x80 || o + 0x1C > data.Length) return [];
            var p = new System.Numerics.Vector3(
                BitConverter.ToSingle(data, (int)o + 0x10), BitConverter.ToSingle(data, (int)o + 0x14), BitConverter.ToSingle(data, (int)o + 0x18));
            if (!float.IsFinite(p.X) || !float.IsFinite(p.Y) || !float.IsFinite(p.Z) || p.Length() > 5) return [];
            result.Add(p);
        }
        return result;
    }

    /// <summary>The <see cref="ReadParts"/> key of the pop-up headlight bones (always drawn).</summary>
    public const string PopupHeadlights = "(popup headlights)";

    /// <summary>
    /// The body-part slots of the vehicle model object (pack root +0x08; customisation.md "Body parts") in the order
    /// the draw mask FUN_00302478 tests them: the table offset, the `.carcfg` key whose car field selects it, and the
    /// entries per part index (2 for the rear-bumper pairs). Each table holds 24 part indices of node indices (−1 or 0:
    /// none).
    /// </summary>
    public static readonly (int Table, string Key, int PerIndex)[] PartSlots =
    [
        (0x2AFC, "FrontBumperIdx", 1), (0x2B5C, "RearBumperIdx", 1), (0x2BBC, "SideSkirtIdx", 1), (0x2C7C, "HoodIdx", 1),
        (0x2C1C, "SpoilerIdx", 1), (0x2CDC, "BlowerIdx", 1), (0x2E34, "TaillightGeomIdx", 1), (0x2FD4, "BrushGuardIdx", 1),
        (0x3034, "FrontGrillIdx", 1), (0x30F4, "WheelieBarIdx", 1), (0x2F54, "ExhaustSide", 1), (0x2E94, "RearBumperIdx", 2),
        // The body variants (8 entries): FUN_002F94C8 sets car +0x24 (the parts draw's selected set) for
        // table[BodyIdx] and clears the rest, as for the other slots; FUN_00302478 leaves them out of its list.
        (0x2FB4, "BodyIdx", 1),
        // The one-shot kits (FUN_002F94C8, car +0x11A4).
        (0x3094, "OneShotKitIdx", 1),
    ];

    /// <summary>
    /// Every body part of the car: (`.carcfg` key, part index, node name) for each non-empty entry of the
    /// <see cref="PartSlots"/> tables (node records model +0xDC → +8, 0x44 bytes, name at +0xC). Empty when the model
    /// object is missing.
    /// </summary>
    /// <remarks>Also lists the pop-up headlight bones (table +0x2DD4, 4 entries) under the key
    /// <see cref="PopupHeadlights"/>: FUN_002F94C8 always sets them in the parts draw's selected set (car +0x24) and
    /// hands each to the car's animator (FUN_00308230 kind 0xC), so they are drawn whatever the config.</remarks>
    public static List<(string Key, int Index, string Node)> ReadParts(byte[] data)
    {
        var result = new List<(string, int, string)>();
        if (data.Length < 0x90) return result;
        uint baseAddr = U32(data, 0);
        int Ptr(long at)
        {
            if (at < 0 || at + 4 > data.Length) return -1;
            uint p = U32(data, (int)at);
            long o = (long)p - baseAddr + 0x80;
            return p == 0 || o < 0x80 || o >= data.Length ? -1 : (int)o;
        }
        int m = Ptr(0x88);
        if (m < 0 || m + 0x31B4 > data.Length) return result;
        int dc = Ptr(m + 0xDC), nodes = dc < 0 ? -1 : Ptr(dc + 8);
        int count = BitConverter.ToInt32(data, m + 0x328);
        if (nodes < 0) return result;
        foreach (var (table, key, per) in PartSlots.Append((0x2DD4, PopupHeadlights, 1)))
            for (int j = 0; j < (table == 0x2FB4 ? 8 : table == 0x2DD4 ? 4 : 24) * per; j++)
            {
                int node = BitConverter.ToInt32(data, m + table + 4 * j);
                if (node <= 0 || node >= count) continue;
                int name = Ptr(nodes + node * 0x44 + 0xC);
                if (name < 0) continue;
                int end = Array.IndexOf(data, (byte)0, name);
                if (end < 0) continue;
                // The blower table is indexed by car +0x1200 = `BlowerIdx` − 1 (FUN_002C6678), so entry j is BlowerIdx j + 1
                // and BlowerIdx 0 shows none.
                result.Add((key, j / per + (key == "BlowerIdx" ? 1 : 0), System.Text.Encoding.ASCII.GetString(data, name, end - name)));
            }
        return result;
    }

    /// <summary>
    /// The camera volumes of the vehicle model object (model +0x3888; customisation.md "Camera volumes", R-27): each
    /// record's kind (+0xC) and planes (+4 count, +8 → 32 bytes apart: normal xyz, d), four floats per plane in car
    /// space. A point is inside when n · p ≥ d for every plane (FUN_00308358 counts it outside at any n · p − d &lt; 0).
    /// Also the pop-up headlight entry FUN_002F94C8 leaves bound to kind 12: it binds every entry of table +0x2DD4 that
    /// is not −1 to the same record (FUN_00308230 takes the first record of the kind), so the last one stays. Empty
    /// and null when the object is missing.
    /// </summary>
    public static (List<(int Kind, float[] Planes)> Volumes, int? PopupBound) ReadCameraVolumes(byte[] data)
    {
        var volumes = new List<(int, float[])>();
        if (data.Length < 0x90) return (volumes, null);
        uint baseAddr = U32(data, 0);
        int Ptr(long at)
        {
            if (at < 0 || at + 4 > data.Length) return -1;
            uint p = U32(data, (int)at);
            long o = (long)p - baseAddr + 0x80;
            return p == 0 || o < 0x80 || o >= data.Length ? -1 : (int)o;
        }
        int m = Ptr(0x88);
        if (m < 0 || m + 0x388C > data.Length) return (volumes, null);
        int? popup = null;
        for (int j = 0; j < 4; j++)
            if (BitConverter.ToInt32(data, m + 0x2DD4 + 4 * j) != -1) popup = j;
        int list = Ptr(m + 0x3888);
        if (list < 0) return (volumes, popup);
        int count = BitConverter.ToInt32(data, list + 4), recs = Ptr(list + 8);
        for (int i = 0; recs >= 0 && i < count && recs + 16 * i + 16 <= data.Length; i++)
        {
            int r = recs + 16 * i, n = BitConverter.ToInt32(data, r + 4), planes = Ptr(r + 8);
            if (n < 0 || n > 64 || (n > 0 && (planes < 0 || planes + 32 * n > data.Length))) continue;
            var f = new float[4 * n];
            for (int k = 0; k < 4 * n; k++) f[k] = BitConverter.ToSingle(data, planes + 32 * (k / 4) + 4 * (k % 4));
            volumes.Add((BitConverter.ToInt32(data, r + 12), f));
        }
        return (volumes, popup);
    }

    /// <summary>
    /// The wheel records the parts draw's wheel loops walk (FUN_00304278): model +0x3824 / +0x3828 (the left array,
    /// `whl_l0`, `whl_l1`) and +0x3844 / +0x3848 (the right, `whl_r0`, `whl_r1`; vehicle-setup.md 2.7), each record's
    /// bone position (+0x10), in the order of the camera volume kinds 18..21 that gate them (R-27). Null for a missing
    /// record.
    /// </summary>
    public static System.Numerics.Vector3?[] ReadVolumeWheels(byte[] data)
    {
        var result = new System.Numerics.Vector3?[4];
        if (data.Length < 0x90) return result;
        uint baseAddr = U32(data, 0);
        int Ptr(long at)
        {
            if (at < 0 || at + 4 > data.Length) return -1;
            uint p = U32(data, (int)at);
            long o = (long)p - baseAddr + 0x80;
            return p == 0 || o < 0x80 || o >= data.Length ? -1 : (int)o;
        }
        int m = Ptr(0x88);
        if (m < 0 || m + 0x384C > data.Length) return result;
        int[] offsets = [0x3824, 0x3828, 0x3844, 0x3848];
        for (int i = 0; i < 4; i++)
        {
            int r = Ptr(m + offsets[i]);
            if (r < 0 || r + 0x1C > data.Length) continue;
            result[i] = new(BitConverter.ToSingle(data, r + 0x10), BitConverter.ToSingle(data, r + 0x14), BitConverter.ToSingle(data, r + 0x18));
        }
        return result;
    }

    /// <summary>
    /// The exhaust outlet tables of the vehicle model object (pack root +0x08; particles.md "Car exhaust effect", GU-34),
    /// as FUN_002ED808 reads them: the variant count +0x3194, the side-exhaust flag +0x3198, the side list counts
    /// +0x1710 (16 ints), the side lists +0x2970 (16 × 4 bone indices, −1 empty), the plain pair +0x1590 and the
    /// rear-bumper pairs +0x2E94. Null when the object is missing.
    /// </summary>
    public static (int Variants, int SideFlag, int[] SideCounts, int[][] Sides, int[] Plain, int[][] Pairs)? ReadExhaustTables(byte[] data)
    {
        if (data.Length < 0x90) return null;
        uint baseAddr = U32(data, 0);
        uint p = U32(data, 0x88);
        long m = (long)p - baseAddr + 0x80;
        if (p == 0 || m < 0x80 || m + 0x3830 > data.Length) return null;
        int I(long at) => BitConverter.ToInt32(data, (int)at);
        var counts = Enumerable.Range(0, 16).Select(k => I(m + 0x1710 + 4 * k)).ToArray();
        var sides = Enumerable.Range(0, 16).Select(s => Enumerable.Range(0, 4).Select(k => I(m + 0x2970 + 16 * s + 4 * k)).ToArray()).ToArray();
        // +0x1590: the plain pair (`carexhaust0/1`); +0x2E94: a pair per rear-bumper variant (`b<n>_exhaust0/1`).
        int variants = Math.Clamp(I(m + 0x3194), 0, 64);
        var plain = new[] { I(m + 0x1590), I(m + 0x1594) };
        var pairs = Enumerable.Range(0, variants).Select(n => new[] { I(m + 0x2E94 + 8 * n), I(m + 0x2E98 + 8 * n) }).ToArray();
        return (I(m + 0x3194), I(m + 0x3198), counts, sides, plain, pairs);
    }

    /// <summary>
    /// The two bones the damaged engine smokes from (model object +0x3154 / +0x3158, FUN_002EFD98 at 0x2F0484); empty
    /// without a model object. All 94 car packs have both.
    /// </summary>
    public static int[] ReadEngineSmokeBones(byte[] data)
    {
        if (data.Length < 0x90) return [];
        uint p = U32(data, 0x88);
        long m = (long)p - U32(data, 0) + 0x80;
        if (p == 0 || m < 0x80 || m + 0x3830 > data.Length) return [];
        return [BitConverter.ToInt32(data, (int)m + 0x3154), BitConverter.ToInt32(data, (int)m + 0x3158)];
    }

    /// <summary>
    /// The player's headlight cone (glow.md "Headlight cone"): the bone it hangs on (model object +0x2AF8, −1: the car
    /// itself; FUN_002FD818 at pass 0x80) and its record (+0x3864, fields registered by FUN_001D6600). Null without them.
    /// </summary>
    public static (int Bone, HeadlightCone Record)? ReadHeadlightCone(byte[] data)
    {
        if (data.Length < 0x90) return null;
        long b = U32(data, 0);
        long m = U32(data, 0x88) - b + 0x80;
        if (U32(data, 0x88) == 0 || m < 0x80 || m + 0x3868 > data.Length) return null;
        long r = U32(data, (int)m + 0x3864) - b + 0x80;
        if (r < 0x80 || r + 0x64 > data.Length) return null;
        float F(int o) => BitConverter.ToSingle(data, (int)r + o);
        return (BitConverter.ToInt32(data, (int)m + 0x2AF8), new HeadlightCone(
            (F(0x20), F(0x24), F(0x28)), (F(0x2C), F(0x30), F(0x34)), F(0x38), F(0x40), F(0x44), F(0x48), F(0x54), BitConverter.ToInt32(data, (int)r + 0x60)));
    }

    /// <summary>The cone's record: `xscale`.., `xOffset`.., `m_hiBeamYScale`, `sharpness`, `falloff`, `m_aimTweak`,
    /// `m_hiBeamTweak` and the count a layer adds (+0x60, not a registered field).</summary>
    public sealed record HeadlightCone((float X, float Y, float Z) Scale, (float X, float Y, float Z) Offset, float HiBeamYScale, float Sharpness, float Falloff, float AimTweak, float HiBeamTweak, int Intensity);

    /// <summary>
    /// A two-wheeler's per-wheel width value v (front, rear) the parts draw FUN_00304278 multiplies into the tyre and rim
    /// width (x row × 0.89 × 4v): the vehicle model object (pack root +0x08) → wheel bone record (+0x3824 / +0x3828, bone
    /// index +8) → model +0xDC → +8 (0x44-byte records by bone index) → record +0x40 → +0x24. Null when any link is
    /// missing (the game then reads DAT_00708268).
    /// </summary>
    public static (float Front, float Rear)? ReadBikeWheelWidths(byte[] data)
    {
        if (data.Length < 0x90) return null;
        uint baseAddr = U32(data, 0);
        int Ptr(int at)
        {
            if (at < 0 || at + 4 > data.Length) return -1;
            uint p = U32(data, at);
            long o = (long)p - baseAddr + 0x80;
            return p == 0 || o < 0x80 || o + 4 > data.Length ? -1 : (int)o;
        }
        int m = Ptr(0x88);
        if (m < 0 || m + 0x3830 > data.Length || BitConverter.ToInt32(data, m + 0x3814) != 2) return null;
        int dc = Ptr(m + 0xDC), arr = dc < 0 ? -1 : Ptr(dc + 8);
        float? V(int key)
        {
            int bone = Ptr(m + key);
            if (bone < 0 || arr < 0) return null;
            int obj = Ptr(arr + BitConverter.ToInt32(data, bone + 8) * 0x44 + 0x40);
            if (obj < 0 || obj + 0x28 > data.Length) return null;
            float v = BitConverter.ToSingle(data, obj + 0x24);
            return float.IsFinite(v) && v > 0 ? v : null;
        }
        return V(0x3824) is { } f && V(0x3828) is { } r ? (f, r) : null;
    }

    /// <summary>
    /// Fallback for cars without "axleN" names: the wheel block is four (x, y, z) triplets 28 bytes apart,
    /// ordered left/right front then left/right rear (x mirrored per axle, equal heights, axles at -Z and +Z).
    /// </summary>
    private static IReadOnlyList<System.Numerics.Vector3> FindWheelBlock(byte[] data)
    {
        System.Numerics.Vector3 At(int o) => new(BitConverter.ToSingle(data, o), BitConverter.ToSingle(data, o + 4), BitConverter.ToSingle(data, o + 8));
        for (int o = 0x80; o + 3 * 28 + 12 <= data.Length; o += 4)
        {
            var w = new[] { At(o), At(o + 28), At(o + 56), At(o + 84) };
            bool ok = w.All(v => float.IsFinite(v.X) && v.Y is > 0.12f and < 0.7f && Math.Abs(v.X) is > 0.4f and < 1.2f)
                      && w[0].X < 0 && w[1].X > 0 && w[2].X < 0 && w[3].X > 0
                      && Math.Abs(w[0].X + w[1].X) < 0.02f && Math.Abs(w[2].X + w[3].X) < 0.02f
                      && Math.Abs(w[0].Z - w[1].Z) < 0.02f && Math.Abs(w[2].Z - w[3].Z) < 0.02f
                      && w[0].Z < -0.5f && w[2].Z > 0.5f
                      && Math.Abs(w[0].Y - w[2].Y) < 0.1f;
            if (ok) return w;
        }
        return [];
    }

    /// <summary>
    /// Shader instances in file order: each ".shadert" template name with the parameter strings that follow it
    /// (texture names, runtime slots such as __envmap__, colour parameter sets). Assumed to be the car's shader
    /// list, indexed by material shader index (see docs/formats/car-definition.md).
    /// </summary>
    public static IReadOnlyList<(string Template, IReadOnlyList<string> Params)> ReadShaders(byte[] data) =>
        ReadShaderTable(data) is { Count: > 0 } table ? table.Select(t => (t, (IReadOnlyList<string>)[])).ToList() : ReadShadersByOrder(data);

    /// <summary>
    /// Mesh names from the LOD descriptors: each descriptor has a mesh-header pointer array at +8 and a parallel
    /// array of name pointers at +12 (e.g. "vroot_lodGroup1_HLOD_shell_h.mesh", "vroot_Suspension_Arm_Front_L_Front_L.mesh").
    /// Returns header offset -> name.
    /// </summary>
    public static IReadOnlyDictionary<int, string> MeshNames(byte[] data)
    {
        var names = new Dictionary<int, string>();
        if (FindLodDescriptors(data) is not { } lods) return names;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        foreach (int d in lods)
        {
            if (d + 16 > data.Length || !Valid(U32(data, d + 8)) || !Valid(U32(data, d + 12))) continue;
            int meshes = Reb(U32(data, d + 8)), nameList = Reb(U32(data, d + 12));
            int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(d + 2));
            for (int i = 0; i < count && meshes + i * 4 + 4 <= data.Length && nameList + i * 4 + 4 <= data.Length; i++)
            {
                uint m = U32(data, meshes + i * 4), n = U32(data, nameList + i * 4);
                // A null mesh is a part loaded from its own .mesh.pck (spoilers, kits): skip it, not the rest.
                if (m == 0) continue;
                if (!Valid(m) || !Valid(n)) break;
                int s = Reb(n), end = Array.IndexOf(data, (byte)0, s);
                if (end <= s) break;
                names[Reb(m)] = System.Text.Encoding.ASCII.GetString(data, s, end - s);
            }
        }
        return names;
    }

    /// <summary>
    /// Every LOD descriptor mesh by name (e.g. "lonsht1_dub_300c.mesh"): its LOD level (the descriptor's index in
    /// <see cref="FindLodDescriptors"/>) and the bone it hangs on (the descriptor's +16 list). The first name wins.
    /// </summary>
    public static IReadOnlyDictionary<string, (int Lod, int Bone)> MeshLodBones(byte[] data)
    {
        var map = new Dictionary<string, (int, int)>(StringComparer.OrdinalIgnoreCase);
        if (FindLodDescriptors(data) is not { } lods) return map;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        for (int level = 0; level < lods.Length; level++)
        {
            int d = lods[level];
            if (d + 20 > data.Length || !Valid(U32(data, d + 12)) || !Valid(U32(data, d + 16))) continue;
            int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(d + 2));
            int nameList = Reb(U32(data, d + 12)), boneList = Reb(U32(data, d + 16));
            for (int i = 0; i < count && nameList + i * 4 + 4 <= data.Length && boneList + i * 4 + 4 <= data.Length; i++)
            {
                uint n = U32(data, nameList + i * 4);
                if (!Valid(n)) break;
                int s = Reb(n), end = Array.IndexOf(data, (byte)0, s);
                if (end <= s) break;
                map.TryAdd(System.Text.Encoding.ASCII.GetString(data, s, end - s), (level, (int)U32(data, boneList + i * 4)));
            }
        }
        return map;
    }

    /// <summary>
    /// The bone each LOD mesh hangs on: a LOD descriptor (tag 0x7A0EF0) is { u16 2, u16 meshes, tag, ptr mesh
    /// headers, ptr names, ptr bone indices (u32 per mesh, into <see cref="ReadSkeleton"/>) }. Returns header offset
    /// → bone index (350Z LOD 0: the suspension arms 2-5, `neonglow.mesh` 15 `neon`, the trunk 16 `trunkbone`).
    /// </summary>
    public static IReadOnlyDictionary<int, int> MeshBones(byte[] data)
    {
        var bones = new Dictionary<int, int>();
        if (FindLodDescriptors(data) is not { } lods) return bones;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        foreach (int d in lods)
        {
            if (d + 20 > data.Length || !Valid(U32(data, d + 8)) || !Valid(U32(data, d + 16))) continue;
            int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(d + 2));
            int meshes = Reb(U32(data, d + 8)), boneList = Reb(U32(data, d + 16));
            for (int i = 0; i < count && meshes + i * 4 + 4 <= data.Length && boneList + i * 4 + 4 <= data.Length; i++)
            {
                uint m = U32(data, meshes + i * 4);
                // A null mesh is a package part (its own .mesh.pck, bound by name): the list goes on after it (the
                // Lancer's LOD 0 lists its trunk, entries 26..28 on bone 16, after 21 spoiler entries).
                if (m == 0) continue;
                if (!Valid(m)) break;
                bones[Reb(m)] = (int)U32(data, boneList + i * 4);
            }
        }
        return bones;
    }

    /// <summary>
    /// Bone rest matrices in car space: each bone's local matrix is FUN_00240040(rotation) with the offset as its
    /// translation, composed down the chain (row vectors: local · parent world).
    /// </summary>
    /// <summary>
    /// The exhaust outlet tags (`carexhaust0/1`, `b&lt;n&gt;_exhaust0/1`; particles.md "Car exhaust effect"): named
    /// node records <c>{ ptr name, u32 bone + 1, ptr }</c> (the same tag records as <c>drop_shadow</c> / <c>whl_l0</c>),
    /// found by the record that points at each name string. Returns tag → bone index.
    /// </summary>
    public static IReadOnlyDictionary<string, int> ReadExhaustTags(byte[] data)
    {
        var tags = new Dictionary<string, int>();
        if (data.Length < 0x100) return tags;
        uint baseAddr = BinaryPrimitives.ReadUInt32LittleEndian(data) - 0x80;
        var names = new Dictionary<uint, string>();
        foreach (System.Text.RegularExpressions.Match m in System.Text.RegularExpressions.Regex.Matches(
                     System.Text.Encoding.Latin1.GetString(data), @"(?<![a-z0-9_])(carexhaust\d|b\d+_exhaust\d|engine_smk_\d|engine_fire_(?:left|right)|turbo_smoke\d|glow_[a-z0-9_]+)\x00"))
            names[baseAddr + (uint)m.Index] = m.Groups[1].Value;
        for (int o = 0; o + 8 <= data.Length; o += 4)
        {
            uint p = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(o));
            if (!names.TryGetValue(p, out var name)) continue;
            int idx = BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(o + 4));
            if (idx > 0 && idx < 4096) tags.TryAdd(name, idx - 1);
        }
        return tags;
    }

    /// <summary>
    /// The bone tables of the vehicle model object (pack root +0x08) that FUN_002FC880's bone writers read (see
    /// <see cref="CarBoneRig"/>). Null when the object or the skeleton is missing.
    /// </summary>
    public static CarBoneRig? ReadBoneRig(byte[] data)
    {
        if (data.Length < 0x90) return null;
        uint baseAddr = U32(data, 0);
        int Ptr(long at)
        {
            if (at < 0 || at + 4 > data.Length) return -1;
            uint p = U32(data, (int)at);
            long o = (long)p - baseAddr + 0x80;
            return p == 0 || o < 0x80 || o >= data.Length ? -1 : (int)o;
        }
        int m = Ptr(0x88);
        if (m < 0 || m + 0x3888 > data.Length) return null;
        int dc = Ptr(m + 0xDC), arr = dc < 0 ? -1 : Ptr(dc + 8);
        if (arr < 0) return null;
        int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(dc));
        int I(int at) => BitConverter.ToInt32(data, m + at);
        float[] F(int at, int n) => Enumerable.Range(0, n).Select(k => BitConverter.ToSingle(data, at + 4 * k)).ToArray();
        int Bone(int at) { int b = I(at); return b >= 0 && b < count ? b : -1; }
        int[] Table(int at, int n) => Enumerable.Range(0, n).Select(k => Bone(at + 4 * k)).ToArray();
        var tips = new List<(int, int, int, float[], float[], float[])>();
        for (int n = 0; n < 24; n++)
            for (int k = 0; k < 2; k++)
            {
                int bone = Bone(0x2E94 + 8 * n + 4 * k);
                if (bone < 0) continue;
                int obj = Ptr(arr + bone * 0x44 + 0x40);
                var lo = obj >= 0 && obj + 0x30 <= data.Length ? F(obj + 0x18, 3) : new float[3];
                var hi = obj >= 0 && obj + 0x30 <= data.Length ? F(obj + 0x24, 3) : new float[3];
                tips.Add((n, k, bone, F(m + 0xE8 + 0x18 * n + 0xC * k, 3), lo, hi));
            }
        // Entries without a bone keep the build tool's 0xCD filler; only the bound ones go out.
        var aero = new List<(int, int, float[], float[], float[])>();
        for (int i = 0; i < 5; i++)
            if (Bone(0x2DC0 + 4 * i) is var b and >= 0)
                aero.Add((i, b, F(m + 0x36A0 + 0xC * i, 3), F(m + 0x36DC + 0xC * i, 3), F(m + 0x3720 + 0x30 * i, 12)));
        var popups = Table(0x2DD4, 4);
        var valves = Table(0x2D3C, 24);
        var parts = new List<(int, int)>();
        int[] records = [0x3824, 0x3844, 0x3828, 0x3848];
        for (int k = 0; k < records.Length; k++)
        {
            int rec = Ptr(m + records[k]);
            if (rec < 0 || rec + 0x10 > data.Length) continue;
            int b = BitConverter.ToInt32(data, rec + 0x0C);
            if (b >= 0 && b < count) parts.Add((k, b));
        }
        return new CarBoneRig(tips, Table(0x2CDC, 24), valves, Enumerable.Range(0, 24).Select(k => valves[k] >= 0 ? F(m + 0x31C0 + 0x30 * k, 12) : new float[12]).ToArray(),
            Bone(0x2D9C), popups, popups.Any(b => b >= 0) ? BitConverter.ToSingle(data, m + 0x3640) : 0, aero, Table(0x2F54, 24))
        { NeonShadow = Bone(0x2DA0), Fork = Bone(0x2DA4), Handlebars = Bone(0x2DAC), WheelParts = parts };
    }

    public static System.Numerics.Matrix4x4[] RestPose(IReadOnlyList<CarBone> skeleton)
    {
        var world = new System.Numerics.Matrix4x4[skeleton.Count];
        for (int i = 0; i < skeleton.Count; i++)
        {
            var b = skeleton[i];
            var local = EulerMatrix(b.Rotation);
            local.Translation = b.Offset;
            world[i] = b.Parent < 0 || b.Parent >= i ? local : local * world[b.Parent];
        }
        return world;
    }

    /// <summary>Vtable of the shader table header: { vtable, ptr entries, u16 count, u16 capacity, ... }.</summary>
    public const uint ShaderTableVtable = 0x007A1138;

    /// <summary>
    /// The car's shader table (material shader index -> template). Entries point at shader instances whose
    /// template name pointer is at +0x28; a few point at container objects (multi-pass combinations), for
    /// which the first shader instance after the container is used.
    /// </summary>
    public static IReadOnlyList<string>? ReadShaderTable(byte[] data) => ReadShaderTableFull(data)?.Select(s => s.Template).ToList();

    /// <summary>Vtable of a texture binding: { vtable, u8 2, u16 1, ptr name, runtime texture pointer }.</summary>
    public const uint TextureBindingVtable = 0x007A1260;

    /// <summary>
    /// The shader table with each shader's first named texture: a shader instance's +0x10 points at its binding
    /// array, whose leading entries are texture bindings (vtable 0x007A1260, shifted by the pack's tag set) with the
    /// name pointer at +8. Runtime slots ("__envmap__", "__decal__", …) are skipped. E.g. the 350Z's lit_textured
    /// shaders bind "tl1elgte_01", "grill_00"; its carbon_fiber "fx_carbon_fiber".
    /// </summary>
    public static IReadOnlyList<(string Template, string? Texture)>? ReadShaderTableFull(byte[] data) =>
        ReadShaderBindings(data)?.Select(s => (s.Template, s.Bindings.FirstOrDefault(n => !n.StartsWith("__", StringComparison.Ordinal)))).ToList();

    /// <summary>
    /// GU-112: the spin-blur textures of a rim's shader instance (`more_chrome_wheel`, `single_pass_wheel`,
    /// `wheel_floating_poly`, and the bikes' brake discs, whose classes run the same constructor FUN_003BD2B8), as FUN_003BD390 resolved them into +0x38 / +0x3C / +0x40 (`_m`, `_m_b1`, `_m_b2`), by the
    /// pick FUN_003BD4E8 makes for a spin up to π / 8, up to π / 2 and above: a missing one takes the next lower, and
    /// all three are the first while the flag +0x4C is clear (`noswap`). Null for other templates.
    /// </summary>
    public static string[]? RimBlurTextures(byte[] data, int index)
    {
        if (ReadShaderBindings(data) is not { } binds || index < 0 || index >= binds.Count
            || binds[index].Template is not ("more_chrome_wheel" or "single_pass_wheel" or "wheel_floating_poly" or "bike_brake_rotor" or "bike_brake_rotor_no_glow")
            || ShaderTableObjects(data) is not { } table || table.Objects[index] is not int obj) return null;
        obj = ShaderInstance(data, obj) ?? obj;
        if (obj + 0x50 > data.Length) return null;
        var names = new string[3];
        for (int i = 0; i < 3; i++)
            if (BoundTextureName(data, U32(data, obj + 0x38 + 4 * i)) is { } name && (i == 0 || data[obj + 0x4C] != 0)) names[i] = name;
            else if (i == 0) return null;
            else names[i] = names[i - 1];
        return names;
    }

    /// <summary>GU-169: `bike_brake_rotor_no_glow`'s own colour (+0x50..+0x58) and ambient lift (+0x5C), which its
    /// constructor FUN_003BA2F0 reads from the shader's arguments (defaults 1, 1, 1, 0.2). Null for other templates.</summary>
    public static System.Numerics.Vector4? RotorColour(byte[] data, int index)
    {
        if (ReadShaderBindings(data) is not { } binds || index < 0 || index >= binds.Count || binds[index].Template != "bike_brake_rotor_no_glow"
            || ShaderTableObjects(data) is not { } table || table.Objects[index] is not int obj) return null;
        obj = ShaderInstance(data, obj) ?? obj;
        if (obj + 0x60 > data.Length) return null;
        float F(int at) => BitConverter.ToSingle(data, obj + at);
        return new(F(0x50), F(0x54), F(0x58), F(0x5C));
    }

    /// <summary>A texture pointer's name: a by-name binding (vtable 0x007A1260, name +8) or the pack's resident texture
    /// object (tag 0x007A14A0, name +0x78).</summary>
    private static string? BoundTextureName(byte[] data, uint p)
    {
        uint baseAddr = U32(data, 0);
        bool Valid(uint q) => q >= baseAddr && q - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint q) => (int)(q - baseAddr + 0x80);
        if (!Valid(p)) return null;
        int b = Reb(p);
        if (b + 0x7C > data.Length) return null;
        int nameAt = Vehicles.VehicleAudio.TagDeltas.Any(dl => U32(data, b) == TextureBindingVtable + dl) ? b + 8
            : Vehicles.VehicleAudio.TagDeltas.Any(dl => U32(data, b) == TextureObjectTag + dl) ? b + 0x78 : -1;
        if (nameAt < 0 || !Valid(U32(data, nameAt))) return null;
        int s = Reb(U32(data, nameAt)), end = Array.IndexOf(data, (byte)0, s);
        return end <= s ? null : System.Text.Encoding.ASCII.GetString(data, s, end - s);
    }

    /// <summary>
    /// The texture names of one pass layer of a shader instance: a layer at <paramref name="layer"/> (the instance's
    /// first at +8, each next one at its +0x1C) holds its texture array at +8 (count byte +0x18), each entry a by-name
    /// binding (vtable 0x007A1260, name +8) or the pack's resident texture object (tag 0x007A14A0, name +0x78).
    /// </summary>
    private static List<string> LayerTextures(byte[] data, int layer)
    {
        int obj = layer - 8;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        var names = new List<string>();
        if (obj + 0x14 > data.Length || !Valid(U32(data, obj + 0x10))) return names;
        int arr = Reb(U32(data, obj + 0x10));
        for (int i = 0; i < 8 && arr + 4 * i + 4 <= data.Length; i++)
        {
            if (BoundTextureName(data, U32(data, arr + 4 * i)) is not { } name) break;
            names.Add(name);
        }
        return names;
    }

    /// <summary>
    /// The shader table with every texture binding's name in order, runtime slots ("__envmap__", "__decal__", …)
    /// included: the leading entries of a shader instance's +0x10 texture array, each a by-name binding (vtable
    /// 0x007A1260, name +8) or one of the pack's resident texture objects (tag 0x007A14A0, name +0x78: e.g. the
    /// H2's rubber points at `vp_h2_03_trim` itself, the cars' `colored_glass` at `window`).
    /// </summary>
    public static IReadOnlyList<(string Template, IReadOnlyList<string> Bindings)>? ReadShaderBindings(byte[] data)
    {
        if (data.Length < 0x100) return null;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        List<string> TexturesOf(int obj) => LayerTextures(data, obj + 8);
        string? TemplateOf(int obj)
        {
            if (obj + 0x2C > data.Length) return null;
            uint p = U32(data, obj + 0x28);
            if (!Valid(p)) return null;
            int t = Reb(p), end = Array.IndexOf(data, (byte)0, t);
            if (end <= t) return null;
            string s = System.Text.Encoding.ASCII.GetString(data, t, end - t);
            return s.EndsWith(".shadert", StringComparison.Ordinal) ? s[..^8] : null;
        }

        if (ShaderTableObjects(data) is { } objects)
        {
            var result = new List<(string, IReadOnlyList<string>)>(objects.Objects.Count);
            foreach (int? at in objects.Objects)
            {
                string? t = null;
                IReadOnlyList<string> tex = [];
                if (at is int obj)
                {
                    t = TemplateOf(obj);
                    int found = obj;
                    for (int k = obj + 16; t is null && k < Math.Min(data.Length - 0x30, obj + 0x100); k += 16)
                    {
                        t = TemplateOf(k);
                        found = k;
                    }
                    if (t is not null) tex = TexturesOf(found);
                }
                result.Add((t ?? "unknown", tex));
            }
            return result;
        }
        return null;
    }

    /// <summary>
    /// The `colored_glass` instances' own colour, by shader-table index: shader class 0x0E (vtable 0x62F838) keeps
    /// the template call's colour arguments as floats at +0x50..+0x5C (value / 2 / 255, FUN_003B7160) and its draw
    /// setup (vt+0x3C, FUN_003B73B8) writes them as state 8 (`basecolor`, 0x70000080): r, g, b = (int)(f · 255),
    /// alpha = ((int)(a · 255) + 1) &gt;&gt; 1. Returned as the template-style `basecolor` bytes (R, G, B, A = (int)(f · 255))
    /// with the light mode at +0x40 (0 none, 1 headlight, 2 brakelight: the ambient is raised by
    /// `coloredglass_headlightval` / `_brakelightval` while those lights are on). E.g. the 350Z's taillight lens
    /// (shader 37) is (127, 5, 5, 125): translucent red.
    /// </summary>
    public static IReadOnlyDictionary<int, (int R, int G, int B, int A, int Mode)> ReadGlassColours(byte[] data)
    {
        var result = new Dictionary<int, (int, int, int, int, int)>();
        if (data.Length < 0x100) return result;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        for (int o = 0x80; o + 0x10 <= data.Length; o += 16)
        {
            if (!Vehicles.VehicleAudio.TagDeltas.Any(dl => U32(data, o) == ShaderTableVtable + dl) || !Valid(U32(data, o + 4))) continue;
            int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(o + 8));
            int table = Reb(U32(data, o + 4));
            if (count is < 1 or > 256 || table + count * 4 > data.Length) continue;
            for (int i = 0; i < count; i++)
            {
                uint p = U32(data, table + i * 4);
                if (!Valid(p)) continue;
                int obj = Reb(p);
                if (obj + 0x60 > data.Length || data[obj + 4] != 0x0E) continue;
                int B(int k) => (int)(BitConverter.ToSingle(data, obj + 0x50 + 4 * k) * 255f) & 0xFF;
                result[i] = (B(0), B(1), B(2), B(3), (int)U32(data, obj + 0x40));
            }
            return result;
        }
        return result;
    }

    /// <summary>
    /// A float from the car's shader parameter registry: nodes { next, ptr name, f32 value } (FUN_002B3290 registers
    /// a class default when the name is missing; FUN_002B31E8 finds a node by name). Null when the pack has no node
    /// of that name.
    /// </summary>
    public static float? ReadRegistryValue(byte[] data, string name)
    {
        if (data.Length < 0x100) return null;
        uint baseAddr = U32(data, 0);
        var needle = System.Text.Encoding.ASCII.GetBytes(name + "\0");
        for (int s = data.AsSpan(0x80).IndexOf(needle) + 0x80; s >= 0x80; )
        {
            // The node points at the name exactly, so a match ending another string is never referenced.
            var ptr = BitConverter.GetBytes((uint)(s - 0x80 + baseAddr));
            for (int r = data.AsSpan().IndexOf(ptr); r >= 0; )
            {
                if (r % 4 == 0 && r >= 4 && r + 8 <= data.Length) return BitConverter.ToSingle(data, r + 4);
                int next = data.AsSpan(r + 1).IndexOf(ptr);
                r = next < 0 ? -1 : r + 1 + next;
            }
            int more = data.AsSpan(s + 1).IndexOf(needle);
            s = more < 0 ? -1 : s + 1 + more;
        }
        return null;
    }

    /// <summary>
    /// `car_window` (shader class 0x0D, vtable 0x62F7E0) draws with `basecolor` = the registry's `tintR..A`
    /// (FUN_003B7AE8; class defaults 0.25, 0.285, 0.25, 0.5 registered by FUN_003B7820), as template-style bytes
    /// (int)(f · 255); its texture is the library's `none` (opaque white), or `car_window_blank_dmg` when broken.
    /// </summary>
    public static (int R, int G, int B, int A) ReadWindowTint(byte[] data)
    {
        int B(string n, float def) => (int)((ReadRegistryValue(data, n) ?? def) * 255f) & 0xFF;
        return (B("tintR", 0.25f), B("tintG", 0.285f), B("tintB", 0.25f), B("tintA", 0.5f));
    }

    /// <summary>
    /// R-11: `car_window`'s second pass (VU program 10, vu1.md "`specular2_dc`"): its draw setup FUN_003B7AE8 uploads
    /// mem 53 = (`WinFresnelEnvScale`, `WinFresnelMin` / 2, `WinFresnelMax` / 2, `WinFresnelScale`) from the car's
    /// registry (class defaults 0.2, 0.2, 0.9, 0.99 registered by FUN_003B7820; every pack holds them). Returned
    /// unhalved, in that order.
    /// </summary>
    public static System.Numerics.Vector4 ReadWindowFresnel(byte[] data) => new(
        ReadRegistryValue(data, "WinFresnelEnvScale") ?? 0.2f, ReadRegistryValue(data, "WinFresnelMin") ?? 0.2f,
        ReadRegistryValue(data, "WinFresnelMax") ?? 0.9f, ReadRegistryValue(data, "WinFresnelScale") ?? 0.99f);

    /// <summary>
    /// R-11: carbon fibre's base-texture scale (VU program 12, vu1.md "`carbon_fiber_dc`"): the class (0x21; constructor
    /// FUN_003B82D0) keeps +0x30 / +0x34 = 1, or, when the instance has five arguments, its
    /// arguments [3] and [4] parsed as floats (the packs hold 1 or 20), and its draw setup FUN_003B86D8 uploads mem 52 = (+0x30, +0x30 / 2 when
    /// &gt; 1.1 else 0, 0, 0): pass 1's STQ is (UV · mem 52.x − mem 52.y) · Q. Value: (mem 52.x, mem 52.y) for the
    /// shader-table entry <paramref name="index"/>, or null when it is not a carbon fibre instance.
    /// </summary>
    public static System.Numerics.Vector2? CarbonUvScale(byte[] data, int index)
    {
        if (ShaderTableObjects(data) is not { } table || index < 0 || index >= table.Objects.Count || table.Objects[index] is not int obj
            || obj + 0x38 > data.Length || (data[obj + 4] & 0x7F) != 0x21) return null;
        float s = BitConverter.ToSingle(data, obj + 0x30);
        return new(s, s > 1.1f ? s * 0.5f : 0f);
    }

    /// <summary>
    /// GU-127: a rim chrome instance's own colour (r, g, b, lift), or null when it takes the registered
    /// `rim_chrome_color_r..a` (the car's `RimChromecolor`). The class draws read a flag byte and, when it is set, four
    /// floats before it instead of the parameter indices after it: FUN_003BDC50 (`more_chrome_wheel_hi_lod` / `_aa` /
    /// `tex_overlay_chrome_wheel_hi_lod`, classes 0x19..0x1B) flag +0x40, colour +0x30..+0x3C; FUN_003BE4D0
    /// (`more_chrome_wheel`, 0x18) flag +0x60, colour +0x50..+0x5C. The template's colour arguments set them.
    /// </summary>
    public static System.Numerics.Vector4? RimOwnColour(byte[] data, int index)
    {
        if (ShaderTableObjects(data) is not { } table || index < 0 || index >= table.Objects.Count || table.Objects[index] is not int obj
            || ShaderInstance(data, obj) is not int k || k + 0x64 > data.Length) return null;
        int at = (data[k + 4] & 0x7F) switch { 0x18 => 0x50, 0x19 or 0x1A or 0x1B => 0x30, _ => -1 };
        if (at < 0 || data[k + at + 0x10] == 0) return null;
        return new(BitConverter.ToSingle(data, k + at), BitConverter.ToSingle(data, k + at + 4), BitConverter.ToSingle(data, k + at + 8),
            BitConverter.ToSingle(data, k + at + 12));
    }

    /// <summary>
    /// The shader instance a table entry stands for: the entry itself when it names its template (+0x28 →
    /// "*.shadert"), else the first 16-byte-aligned object within 0x100 bytes after it that does (as
    /// <see cref="ReadShaderBindings"/> finds it). Null when none does.
    /// </summary>
    public static int? ShaderInstance(byte[] data, int obj)
    {
        uint baseAddr = U32(data, 0);
        for (int k = obj; k < Math.Min(data.Length - 0x30, obj + 0x100); k += 16)
        {
            uint p = U32(data, k + 0x28);
            if (p < baseAddr || p - baseAddr + 0x80 >= (uint)data.Length - 4) continue;
            int t = (int)(p - baseAddr + 0x80), end = Array.IndexOf(data, (byte)0, t);
            if (end > t && System.Text.Encoding.ASCII.GetString(data, t, end - t).EndsWith(".shadert", StringComparison.Ordinal)) return k;
        }
        return null;
    }

    /// <summary>
    /// R-11: the textures of a shader instance's second pass layer (instance +0x24 → layer; its texture array at +8,
    /// count byte +0x18), as the pack compiled them: `masked_chrome`'s pass 2 (`texture %1`) binds `__envmap__` in every
    /// pack, though most instances' first layer names only %0. Null when the entry has no second layer.
    /// </summary>
    public static IReadOnlyList<string>? SecondLayerTextures(byte[] data, int index)
    {
        if (data.Length < 0x100 || ShaderTableObjects(data) is not { } table || index < 0 || index >= table.Objects.Count
            || table.Objects[index] is not int obj || obj + 0x28 > data.Length) return null;
        obj = ShaderInstance(data, obj) ?? obj;
        uint baseAddr = U32(data, 0), p = U32(data, obj + 0x24);
        if (p < baseAddr || p - baseAddr + 0x80 + 0x20 > (uint)data.Length) return null;
        int layer = (int)(p - baseAddr + 0x80);
        return LayerTextures(data, layer).Take(data[layer + 0x18]).ToList();
    }

    /// <summary>
    /// GU-12: the `texgen reflect` of the two car shader classes that bind the paint map (`__metalflake__`,
    /// DAT_00616220) outside carpaint, both drawn by VU program 6 (`noise_cn_lighttexgen_dc`), whose batch loop
    /// 0x160..0x1AD (mem 34 bits 0x30) gives (u, v) = clip.xy × mem 53.x + the normal's clip-space xy, then the texture
    /// matrix (vu1.md "Program 6"). Value: (mem 53.x, the template's scale, its slide, the ambient lift).
    /// <list type="bullet">
    /// <item>`aa_trim` (class 0x28, vtable 0x62F1F4, draw setup FUN_003BB620): mem 53 = (0.439, 1, 1, 1) (FUN_003B5FF0);
    /// the template's scale 1 / slide 0.5; the rig ambient is lifted to amb + (1 − amb) × `trim_color_a` (FUN_002AE1D0).</item>
    /// <item>`carpaint_novinyl` (class 0x3E, vtable 0x62E8FC, FUN_003B6FF0): mem 53 = the registry's (CarPaintEnvScale,
    /// FresnelMin, FresnelMax, FresnelScale) (class defaults 0, 0.2, 0.9, 0.99, FUN_003B6EA8); scale 0.5 / slide 0.5;
    /// no lift.</item>
    /// </list>
    /// </summary>
    public static System.Numerics.Vector4? MetalflakeTexgen(byte[] data, string template) => template switch
    {
        "aa_trim" => new(0.439f, 1f, 0.5f, ReadRegistryValue(data, "trim_color_a") ?? 1f),
        "carpaint_novinyl" => new(ReadRegistryValue(data, "CarPaintEnvScale") ?? 0f, 0.5f, 0.5f, 0f),
        _ => null,
    };

    /// <summary>
    /// R-11: the chrome classes that bind the environment map (`__envmap__`) or its reduced copy (`__specular__`) through
    /// VU program 6's texgen (vu1.md "Program 6's batch entry"). Each class's instance setup (vt+0x3C) re-uploads the rig
    /// ambient as amb + (1 − amb) · lift (FUN_002AE1D0), mem 53 = (x, 1, 1, 1) (`UNPACK` 0x6C014035) and `basecolor` =
    /// (r, g, b) × 255 with alpha 0x80; its draw (vt+0x28) restores the ambient and basecolor 0x80FFFFFF after the
    /// template's passes. (r, g, b, lift) come from the car's registry (class defaults registered by the constructor,
    /// vt+0x24) unless the instance carries its own four template arguments (instance +0x30..+0x3C, flag byte):
    /// <list type="bullet">
    /// <item>`chrome` (class 0x10, vtable 0x62F310; constructor FUN_003BBFA8, setup FUN_003BC230): mem 53.x 0.8;
    /// `chrome_color_r..a` (defaults 1); own arguments when +0x54; with the single argument `headlight` (+0x55) the
    /// lift is the registry's `headlights_on` (default 0, FUN_003C2168) and the colour moves toward the headlight
    /// colour DAT_006D4C60 by it (at 0: the instance's own colour).</item>
    /// <item>`aa_chrome` (class 0x29, vtable 0x62F1B0; FUN_003BB9D0, draw FUN_003BBB88): mem 53.x 0.2;
    /// `chrome_color_r..a`; no own arguments.</item>
    /// <item>`exhaust_chrome` (class 0x11, vtable 0x62F2B8; FUN_003BC670, setup FUN_003BC898 → FUN_003B6088): mem 53.x
    /// 0.8; `side_exhaust_chrome_color_r..a` (defaults 0, 1, 0, 1); own arguments when +0x50.</item>
    /// <item>`masked_chrome` (class 0x12, vtable 0x62F260; FUN_003BCBE8, setup FUN_003BCE08): mem 53.x 0.8;
    /// `chrome_color_r..a`; own arguments (five or more) when +0x40.</item>
    /// </list>
    /// The template's texture matrix is scale 0.5, slide 0.5 for all four. Value: (texgen (mem 53.x, scale, slide,
    /// lift), basecolor bytes) for the shader-table entry <paramref name="index"/>, or null for other templates.
    /// </summary>
    public static (System.Numerics.Vector4 Texgen, (int R, int G, int B, int A) Color)? ChromeSetup(byte[] data, string template, int index)
    {
        (float X, string Prefix, float[] Defaults, int? OwnFlag)? cls = template switch
        {
            "chrome" => (0.8f, "chrome_color_", [1f, 1f, 1f, 1f], 0x54),
            "aa_chrome" => (0.2f, "chrome_color_", [1f, 1f, 1f, 1f], null),
            "exhaust_chrome" => (0.8f, "side_exhaust_chrome_color_", [0f, 1f, 0f, 1f], 0x50),
            "masked_chrome" => (0.8f, "chrome_color_", [1f, 1f, 1f, 1f], 0x40),
            _ => null,
        };
        if (cls is not { } c) return null;
        string[] comp = ["r", "g", "b", "a"];
        float[] v = Enumerable.Range(0, 4).Select(i => ReadRegistryValue(data, c.Prefix + comp[i]) ?? c.Defaults[i]).ToArray();
        if (c.OwnFlag is int flag && ChromeInstance(data, index) is int obj && data[obj + flag] != 0)
        {
            v = Enumerable.Range(0, 4).Select(i => BitConverter.ToSingle(data, obj + 0x30 + 4 * i)).ToArray();
            // `chrome headlight`: the lift is `headlights_on` and the colour moves toward DAT_006D4C60 by it.
            if (template == "chrome" && data[obj + 0x55] != 0)
            {
                float on = ReadRegistryValue(data, "headlights_on") ?? 0f;
                if (on != 0f) throw new InvalidDataException("chrome headlight: headlights_on is not 0 in the pack");
                v[3] = on;
            }
        }
        int B(float f) => (int)(f * 255f) & 0xFF;
        return (new System.Numerics.Vector4(c.X, 0.5f, 0.5f, v[3]), (B(v[0]), B(v[1]), B(v[2]), 255));
    }

    /// <summary>Whether a `chrome` instance has the single argument `headlight` (+0x55): its lift is the registry's
    /// `headlights_on` and its colour moves toward the headlight colour by it (FUN_003BC230).</summary>
    public static bool ChromeIsHeadlight(byte[] data, int index) => ChromeInstance(data, index) is int obj && data[obj + 0x55] != 0;

    /// <summary>`emissive_coplight_pass1`'s side (+0x30, FUN_003C2988: argument `left` 1, `right` 0, else -1), or null
    /// for another template.</summary>
    public static int? CoplightSide(byte[] data, string template, int index) =>
        template == "emissive_coplight_pass1" && ChromeInstance(data, index) is int obj ? (sbyte)data[obj + 0x30] : null;

    private static int? ChromeInstance(byte[] data, int index) =>
        ShaderTableObjects(data) is { } table && index >= 0 && index < table.Objects.Count && table.Objects[index] is int entry
            && ShaderInstance(data, entry) is int obj && obj + 0x58 <= data.Length ? obj : null;

    /// <summary>Whether a chrome instance carries its own colour (<see cref="ChromeSetup"/>), which the car's
    /// `ChromeColor` / `ExhaustChromeColor` does not change.</summary>
    public static bool ChromeHasOwnColour(byte[] data, string template, int index) =>
        template switch { "chrome" => 0x54, "exhaust_chrome" => 0x50, "masked_chrome" => 0x40, _ => (int?)null } is int flag
            && ChromeInstance(data, index) is int obj && data[obj + flag] != 0;

    /// <summary>The registry names of the car's colour slots (the model object +0x84..+0x92, which FUN_002F7F00 and
    /// FUN_002F7E10 write): `chrome_color_r..a` then `side_exhaust_chrome_color_r..a`, null for a slot of −1.</summary>
    public static string?[]? ReadChromeSlots(byte[] data)
    {
        if (data.Length < 0x100) return null;
        uint baseAddr = U32(data, 0);
        long Off(uint p) => p == 0 ? -1 : (long)p - baseAddr + 0x80;
        long m = Off(U32(data, 0x88));
        if (m < 0x80 || m + 0x94 > data.Length) return null;
        string? NameAt(long n)
        {
            if (n < 0x80 || n + 12 > data.Length || Off(U32(data, (int)n + 4)) is var at && (at < 0x80 || at >= data.Length)) return null;
            var text = data.AsSpan((int)at);
            int end = text.IndexOf((byte)0);
            return end is > 0 and < 48 && !text[..end].ContainsAnyExceptInRange((byte)'!', (byte)'~') ? System.Text.Encoding.ASCII.GetString(text[..end]) : null;
        }
        // The node (aligned) whose word +`field` is `value`.
        long Node(uint value, int field)
        {
            var word = BitConverter.GetBytes(value);
            for (int at = 0x80; data.AsSpan(at).IndexOf(word) is >= 0 and var r; at += r + 1)
                if ((at + r) % 4 == 0 && NameAt(at + r - field) is not null) return at + r - field;
            return -1;
        }
        // From a node back to the list's head, which no node points to.
        long head = -1;
        for (int at = 0x80; head < 0 && data.AsSpan(at).IndexOf("chrome_color_r\0"u8) is >= 0 and var r; at += r + 1)
            head = Node((uint)(at + r - 0x80 + baseAddr), 4);
        if (head < 0) return null;
        for (long before = head; before >= 0; before = Node((uint)(before - 0x80 + baseAddr), 0)) head = before;
        var names = new List<string>();
        for (long n = head; NameAt(n) is { } name && names.Count < 256; n = Off(U32(data, (int)n))) names.Add(name);
        return Enumerable.Range(0, 8).Select(i => (int)BitConverter.ToInt16(data, (int)m + 0x84 + 2 * i))
            .Select(i => i >= 0 && i < names.Count ? names[i] : null).ToArray();
    }

    /// <summary>
    /// `aa_trim`'s `basecolor`: its draw setup FUN_003BB620 writes the registry's `trim_color_r..b` (class defaults 1,
    /// FUN_003BB414) as (int)(f · 255) with alpha 0x80, in place of a template basecolor.
    /// </summary>
    public static (int R, int G, int B, int A) ReadTrimTint(byte[] data)
    {
        int B(string n) => (int)((ReadRegistryValue(data, n) ?? 1f) * 255f) & 0xFF;
        return (B("trim_color_r"), B("trim_color_g"), B("trim_color_b"), 255);
    }

    /// <summary>
    /// Each shader instance's first-pass state list (instance +8 → bytes `id value … FF`; an id with bit 6 or 7 set
    /// carries a 4-byte value, else 1 byte; replayed into the state block 0x70000060 + 4·(id &amp; 0x3F) by FUN_002B1F40),
    /// by shader-table index. State 8 is `basecolor` after the template's arguments are substituted (rgb as written,
    /// alpha halved: `basecolor 255 255 255 255` → 0x80FFFFFF; the 350Z's `black_matte` with `tint` 0 → 0).
    /// </summary>
    public static IReadOnlyDictionary<int, IReadOnlyDictionary<int, uint>> ReadShaderStates(byte[] data)
    {
        var result = new Dictionary<int, IReadOnlyDictionary<int, uint>>();
        if (data.Length < 0x100) return result;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        if (ShaderTableObjects(data) is { } objects)
        {
            for (int i = 0; i < objects.Objects.Count; i++)
            {
                if (objects.Objects[i] is not int obj || obj + 0x2C > data.Length) continue;
                // Only instances that name their template (+0x28 → "*.shadert"): containers hold other data here.
                uint t = U32(data, obj + 0x28);
                if (!Valid(t)) continue;
                int te = Array.IndexOf(data, (byte)0, Reb(t));
                if (te < 0 || !System.Text.Encoding.ASCII.GetString(data, Reb(t), te - Reb(t)).EndsWith(".shadert", StringComparison.Ordinal)) continue;
                uint list = U32(data, obj + 8);
                if (!Valid(list)) continue;
                var states = new Dictionary<int, uint>();
                for (int at = Reb(list), n = 0; at < data.Length && data[at] != 0xFF && n < 64; n++)
                {
                    int id = data[at];
                    if ((id & 0xC0) != 0) { if (at + 5 > data.Length) break; states[id & 0x3F] = U32(data, at + 1); at += 5; }
                    else { if (at + 2 > data.Length) break; states[id & 0x3F] = data[at + 1]; at += 2; }
                }
                result[i] = states;
            }
            return result;
        }
        return result;
    }

    /// <summary>
    /// Each shader's draw bucket (R-08; models.md "Car draw sweeps"): instance +4 bits 7..11 (bits 0..6 are the shader
    /// class). The material draw FUN_002A98C8 draws a material only when its table shader's bucket equals the sweep
    /// the model draw was called with; a class constructor sets its default (`car_window` FUN_003B7820: 5) and a
    /// template's `drawbucket` keyword (FUN_002B0AC0, a number or a registered name) overrides it (`car_decal`: 4). By
    /// shader-table index as <see cref="ShaderTableObjects"/> numbers them; a switch shader's own bucket stands for all
    /// its sub-shaders (FUN_002A98C8 reads the table's entry, the switch).
    /// </summary>
    public static IReadOnlyDictionary<int, int> ReadShaderBuckets(byte[] data)
    {
        var result = new Dictionary<int, int>();
        if (ShaderTableObjects(data) is not { } table) return result;
        for (int i = 0; i < table.Objects.Count; i++)
            if (table.Objects[i] is int obj && obj + 8 <= data.Length) result[i] = (int)(U32(data, obj + 4) >> 7 & 0x1F);
        foreach (var (index, _, subs) in table.Switches)
            if (SwitchObject(data, index) is int sw)
                foreach (int s in subs) result[s] = (int)(U32(data, sw + 4) >> 7 & 0x1F);
        return result;
    }

    /// <summary>The shader table's entry <paramref name="index"/> itself (a switch shader's own object).</summary>
    private static int? SwitchObject(byte[] data, int index)
    {
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        for (int o = 0x80; o + 0x10 <= data.Length; o += 16)
        {
            if (!Vehicles.VehicleAudio.TagDeltas.Any(dl => U32(data, o) == ShaderTableVtable + dl) || !Valid(U32(data, o + 4))) continue;
            int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(o + 8));
            int table = (int)(U32(data, o + 4) - baseAddr + 0x80);
            if (count is < 1 or > 256 || table + count * 4 > data.Length) continue;
            if (index >= count || !Valid(U32(data, table + index * 4))) return null;
            return (int)(U32(data, table + index * 4) - baseAddr + 0x80);
        }
        return null;
    }

    /// <summary>
    /// The shader table's objects (file offsets, null where the pointer is invalid) by shader index, with the switch
    /// shaders resolved (customisation.md "Switch shaders"): a switch (class 0x22 the hood, FUN_003B6158; 0x23 the
    /// taillight casing, FUN_003B6318) keeps its sub-shaders at +0x30 (count +0x38) and draws sub-shader
    /// [car variable +0x3C] (FUN_003B62E0 / FUN_003B64F0 → FUN_003B6120). Its own index takes sub-shader 0; the others
    /// are appended after the table, and <c>Switches</c> lists, per switch, its index, variable and the indices of
    /// every sub-shader in order.
    /// </summary>
    public static (List<int?> Objects, List<(int Index, int Variable, int[] Subs)> Switches)? ShaderTableObjects(byte[] data)
    {
        if (data.Length < 0x100) return null;
        uint baseAddr = U32(data, 0);
        bool Valid(uint p) => p >= baseAddr && p - baseAddr + 0x80 < (uint)data.Length - 4;
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        bool Named(int obj)
        {
            if (obj + 0x2C > data.Length || !Valid(U32(data, obj + 0x28))) return false;
            int t = Reb(U32(data, obj + 0x28)), end = Array.IndexOf(data, (byte)0, t);
            return end > t && System.Text.Encoding.ASCII.GetString(data, t, end - t).EndsWith(".shadert", StringComparison.Ordinal);
        }
        for (int o = 0x80; o + 0x10 <= data.Length; o += 16)
        {
            if (!Vehicles.VehicleAudio.TagDeltas.Any(dl => U32(data, o) == ShaderTableVtable + dl) || !Valid(U32(data, o + 4))) continue;
            int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(o + 8));
            int table = Reb(U32(data, o + 4));
            if (count is < 1 or > 256 || table + count * 4 > data.Length) continue;
            var objects = new List<int?>(count);
            var switches = new List<(int, int, int[])>();
            var extra = new List<int?>();
            for (int i = 0; i < count; i++)
            {
                uint p = U32(data, table + i * 4);
                if (!Valid(p)) { objects.Add(null); continue; }
                int obj = Reb(p);
                if (obj + 0x40 <= data.Length && (U32(data, obj + 4) & 0x7F) is 0x22 or 0x23 && Valid(U32(data, obj + 0x30))
                    && U32(data, obj + 0x38) is >= 2 and <= 8)
                {
                    int arr = Reb(U32(data, obj + 0x30)), n = (int)U32(data, obj + 0x38);
                    var subs = Enumerable.Range(0, n).Select(k => Valid(U32(data, arr + 4 * k)) ? Reb(U32(data, arr + 4 * k)) : -1).ToArray();
                    if (subs.All(Named))
                    {
                        objects.Add(subs[0]);
                        var indices = new int[n];
                        indices[0] = i;
                        for (int k = 1; k < n; k++) { indices[k] = count + extra.Count; extra.Add(subs[k]); }
                        switches.Add((i, data[obj + 0x3C], indices));
                        continue;
                    }
                }
                objects.Add(obj);
            }
            objects.AddRange(extra);
            return (objects, switches);
        }
        return null;
    }

    /// <summary>
    /// The car variables the switch shaders read (vehicle model object, pack root +0x08): +0x72 the hood's
    /// (FUN_002FC880 → FUN_002F7BA0 writes `CarbonFiberHood` == 1) and +0x74 the taillight casing's (FUN_002F7BC8 writes
    /// car +0x1210, `TaillightMaterialIdx`). Null when the model object is missing.
    /// </summary>
    public static (int Hood, int Taillight)? ReadSwitchVariables(byte[] data)
    {
        if (data.Length < 0x90) return null;
        uint baseAddr = U32(data, 0);
        uint p = U32(data, 0x88);
        long m = (long)p - baseAddr + 0x80;
        if (p == 0 || m < 0x80 || m + 0x76 > data.Length) return null;
        return (BitConverter.ToInt16(data, (int)m + 0x72), BitConverter.ToInt16(data, (int)m + 0x74));
    }

    /// <summary>Tag of the car pack's own texture objects (the city texture class, tag 0x007A2320 there).</summary>
    public const uint TextureObjectTag = 0x007A14A0;

    /// <summary>
    /// The textures resident in a car pack, by name (e.g. "vp_350z_04_trim"): texture objects (tag 0x007A14A0,
    /// shifted by the pack's tag set) laid out like the city ones (TEX0 +0x10, level slots +0x48, level count +0x86),
    /// with the name pointer at +0x78. The image fixup FUN_002BA7E0 keeps a level slot's pointer only when its
    /// stream handle (slot +8) has no pack bits, as here (handle 0): the texels follow the 0x90-byte header the
    /// slot points at, PSMT8/PSMT4 swizzled as PSMCT32 with the CLUT after the indices. A binding naming such a
    /// texture uses it unless the texture library holds the name (FUN_002B6DC0 → FUN_002B66F0); the library only
    /// holds the shared car textures, so `vp_&lt;car&gt;_trim` is this one.
    /// </summary>
    public static IReadOnlyDictionary<string, Textures.CityTexture> ReadPackTextures(byte[] data)
    {
        var result = new Dictionary<string, Textures.CityTexture>(StringComparer.OrdinalIgnoreCase);
        if (data.Length < 0x100) return result;
        uint baseAddr = U32(data, 0);
        foreach (uint dl in Vehicles.VehicleAudio.TagDeltas)
        {
            foreach (var t in Textures.CityTextures.Find(data, TextureObjectTag + dl - Textures.CityTextures.Tag))
            {
                if (t.Level != 0 || t.DataOffset < 0 || t.ObjectOffset + 0x7C > data.Length) continue;
                uint p = U32(data, t.ObjectOffset + 0x78);
                if (p < baseAddr || p - baseAddr + 0x80 >= (uint)data.Length) continue;
                int s = (int)(p - baseAddr + 0x80), end = Array.IndexOf(data, (byte)0, s);
                if (end <= s) continue;
                result.TryAdd(System.Text.Encoding.ASCII.GetString(data, s, end - s), t);
            }
            if (result.Count > 0) break;
        }
        return result;
    }

    private static IReadOnlyList<(string Template, IReadOnlyList<string> Params)> ReadShadersByOrder(byte[] data)
    {
        var strings = new List<(int Offset, string Text)>();
        int start = -1;
        for (int i = 0x80; i <= data.Length; i++)
        {
            bool printable = i < data.Length && data[i] is >= 0x20 and < 0x7F;
            if (printable && start < 0) start = i;
            else if (!printable && start >= 0)
            {
                if (i - start >= 3) strings.Add((start, System.Text.Encoding.ASCII.GetString(data, start, i - start)));
                start = -1;
            }
        }
        var shaders = new List<(string, IReadOnlyList<string>)>();
        for (int k = 0; k < strings.Count; k++)
        {
            string s = strings[k].Text;
            int at = s.IndexOf(".shadert", StringComparison.Ordinal);
            if (at < 0 || at + 8 != s.Length) continue;
            // Strip leading bytes that happen to be printable (e.g. ">car_window.shadert").
            // Template names are identifiers: take the run of letters, digits and '_' before ".shadert" (bytes before the
            // string can be printable, e.g. "L>car_decal.shadert").
            int first = at;
            while (first > 0 && (char.IsAsciiLetterOrDigit(s[first - 1]) || s[first - 1] == '_')) first--;
            string template = s[first..at];
            var args = strings.Skip(k + 1).Take(3).Select(x => x.Text).TakeWhile(x => !x.EndsWith(".shadert", StringComparison.Ordinal)).ToList();
            shaders.Add((template, args));
        }
        return shaders;
    }

    /// <summary>A preview colour (RGBA 0..1) for a shader template, so cars read correctly without paint/env data.</summary>
    public static System.Numerics.Vector4 PreviewColour(string template) => template switch
    {
        "carpaint" => new(0.65f, 0.08f, 0.08f, 1),                   // default paint; real colour chosen at runtime
        "chrome" or "aa_chrome" or "masked_chrome" or "exhaust_chrome" or "car_decal_chrome" => new(0.82f, 0.83f, 0.86f, 1),
        "rubber" => new(0.08f, 0.08f, 0.08f, 1),
        "black_matte" or "aa_trim" => new(0.12f, 0.12f, 0.13f, 1),
        "car_window" or "colored_glass" => new(0.10f, 0.14f, 0.20f, 0.55f),
        "emissive_headlight" or "player_reverselight" => new(1.0f, 0.97f, 0.85f, 1),
        "emissive_taillight" or "emissive_brakelight" => new(0.85f, 0.05f, 0.05f, 1),
        "licenseplate" => new(0.92f, 0.92f, 0.88f, 1),
        "carbon_fiber" => new(0.15f, 0.15f, 0.16f, 1),
        "drop_shadow" => new(0, 0, 0, 0.35f),
        _ => new(0.55f, 0.55f, 0.57f, 1),                             // lit_textured, default_shiny, ...
    };

    private static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
}

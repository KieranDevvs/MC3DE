using System.Buffers.Binary;
using System.Numerics;

namespace MC3DE.Formats.Physics;

/// <summary>One collision shape of a prop archetype, in the prop's local frame.</summary>
/// <param name="Type">Bound type byte (+0x04): 1 capsule, 2 box, 3 convex hull.</param>
/// <param name="Local">Placement in the prop frame (a composite child's 4 × 3 matrix; identity otherwise).</param>
/// <param name="Geometry">Polygon data for boxes and hulls.</param>
/// <param name="Radius">Capsule radius (+0x4C).</param>
/// <param name="Length">Capsule cylinder length along local Y (+0x50); the end caps add the radius on each side.</param>
/// <param name="Material">Capsule material (+0x54) or box material (+0x1A0, after the six inline polygons: the box's
/// vt+0x44 / vt+0x4C both return FUN_003A3FD8(manager, +0x1A0) through vt+0x30 0x5CDA90), a global
/// <see cref="PhysicsMaterials"/> id; null for hulls, whose
/// polygons carry their own (<see cref="BoundGeometry.MaterialOf"/>).</param>
public sealed record PropShape(int Type, Matrix4x4 Local, BoundGeometry? Geometry, float Radius, float Length, uint? Material);

/// <summary>A prop type's physics archetype (type +0xBC): mass, inertia and its shapes.</summary>
/// <param name="Offset">The rigid body's point in the prop frame (its centre of mass, the pivot and where gravity
/// acts): the top bound's CG offset +0x2C when its flag byte +7 is set, else the origin. The collider places the
/// instance at body − R · that offset (FUN_004DAE98), and the archetype's inertia is about it (the trash can's
/// 18.7 / 4.08 / 18.7 is its 50 kg box about the base). Most props have the flag clear, so they pivot at their base.</param>
/// <param name="StaysPut">Kind-3 archetypes whose s16 at +0x92 is 1 (trees): the collision callback FUN_003889D0 sets
/// the instance's state +0x2F to 2 and hands it back to the level as inactive (level vt+0x20), so they are never
/// knocked over.</param>
/// <param name="ContactElasticity">Kind-3 archetypes' +0x94 when ≥ 0 (0.2 for street lights; −1, none, for trees): the
/// collision pre-process FUN_003888C0 writes it into contact +0x40, the pair's combined elasticity (FUN_004DD248:
/// min(1, eA · eB) of the two materials' +0x2C), so it replaces the material restitution of every contact.</param>
/// <param name="ActivationScale">The inactive → active threshold scale K (FUN_00388F00, prop vt+0x68): kind 3 reads
/// the archetype's s16 +0x90 (30), other kinds the constant DAT_006160A4 (30). FUN_004DF520 activates the prop when the
/// summed contact impulse of a pair exceeds K · √mass (archetype vt+0x24 = +0x1C).</param>
/// <param name="Damping">Kind 2 (`DAMP`, vtable 0x634398) and kind 3 (vtable 0x6273B8, derived from it) archetypes'
/// damping (vt+0x48 returns 1; kind 1, `PHYS` 0x6343E8, returns 0): the six vectors +0x40..+0x7C present by the flags
/// +0x88..+0x8D, applied by the collider's FUN_004DB818 after each integration (city.md "Prop damping"). Null when no
/// flag is set.</param>
public sealed record PropArchetype(string Name, int Kind, float Mass, Vector3 Inertia, Vector3 Offset, IReadOnlyList<PropShape> Shapes, bool StaysPut = false, float GravityScale = 1f, float? ContactElasticity = null, int ActivationScale = PropPhysics.DefaultActivationScale, IReadOnlyList<PropSound>? Sounds = null, PropDamping? Damping = null)
{
    /// <summary>The bound's AABB (+0x08 min, +0x14 max), in the prop frame.</summary>
    public Vector3 BoundMin { get; init; }
    public Vector3 BoundMax { get; init; }

    /// <summary>The bound's sphere centre (+0x20), in the prop frame: the point the level lists the object's cell by
    /// (FUN_004E0980 → FUN_0046BCD0 through the instance matrix). Mostly the AABB's centre, not always.</summary>
    public Vector3 Centre { get; init; }

    /// <summary>The prop type's +0x60 is set (a local frame; on the disc only `a_prop_breakwin_02x`). The base
    /// activation FUN_00388FB0 then skips its player-distance check (FUN_0038EFD0).</summary>
    public bool TypeFrame { get; init; }

    /// <summary>The bound is a composite (type 16), which comes before a car in a contact pair (FUN_004DC5D0).</summary>
    public bool Composite { get; init; }

    /// <summary>FUN_00389F38: wider than 0.8 on every axis. The prop's vt+0x50 (run when its active record is made)
    /// then sets the sleep object's +0x10, so while frozen it still queries the active objects (mask 8).</summary>
    public bool QueriesWhileFrozen => BoundMax.X - BoundMin.X > 0.8f && BoundMax.Y - BoundMin.Y > 0.8f && BoundMax.Z - BoundMin.Z > 0.8f;
}

/// <summary>A damping archetype's terms (the `.phys` `damping { linearC linearV linearV2 angularC angularV angularV2 }`),
/// each null when its present flag is clear.</summary>
public sealed record PropDamping(Vector3? LinearC, Vector3? LinearV, Vector3? LinearV2, Vector3? AngularC, Vector3? AngularV, Vector3? AngularV2);

/// <summary>
/// One of a prop type's six sound records (type +0x34 + 4 · Slot, tag 0x7A8240, city.md "Prop sounds") whose voice
/// FUN_00390498 binds after the fixup (a voice +0x04 and a name +0x1C): the voice's sound is the loaded bank sound
/// `Name` (FUN_00449A48 over DAT_0070E588), its settings the record's as that function applies them to the voice.
/// </summary>
/// <param name="Threshold">Record +0x0C, the contact speed the slot-1 sound needs (FUN_003889D0).</param>
/// <param name="Volume">FUN_0044A638(record +0x08): clamped to 0..1, unless within 0.005 of the voice's +0x24.</param>
/// <param name="Near">FUN_0044BC80(record +0x10, +0x14): near max(+0x10, 0.25) and far +0x14, or, when far &lt; near,
/// the voice's own near +0x54 and far 8 · +0x10.</param>
/// <param name="Exponent">FUN_0044BCD8(record +0x18): the record's exponent when it differs from the voice's +0x64 by
/// more than 0.005 (voice +0x6D set), else DAT_00619348 = 2 (FUN_0044C388 clears +0x6D).</param>
public sealed record PropSound(int Slot, string Name, float Volume, float Threshold, float Near, float Far, float Exponent);

/// <summary>A placed library instance with a physics archetype.</summary>
/// <param name="Index">Position in its class list; with the class, the key of the city scene's render instance
/// (<c>…#prop&lt;class&gt;.&lt;index&gt;@…</c>, ModelLoader.LoadPropLibrary).</param>
public sealed record PropBody(int Archetype, int Class, int Index, Matrix4x4 World, IReadOnlyList<PropPart>? Parts = null);

/// <summary>
/// A break part of a placed instance (city.md "Break parts"): instance +0x14 entry j (+0x00 the part's prop type, +0x04
/// its archetype) and the parent type's offset *(type +0x58)[j] → +0x04 (identity rotation, vt+0x7C FUN_00389EB8).
/// Its render instance is the city node …#prop&lt;class&gt;.&lt;index&gt;~&lt;j&gt;@… (ModelLoader.LoadPropLibrary).
/// </summary>
public sealed record PropPart(int Archetype, Vector3 Offset);

/// <summary>
/// Prop collision and mass data (city.md "Prop physics").
/// <code>
/// prop type +0xBC -> archetype: +0x00 u32 kind (1, or 3 for street lights, poles, trees), +0x04 tag (0x7B08E0 /
///   0x7A24B8), +0x0C -> bound, +0x10 type flags 0x402, +0x14 include flags 0xFFFFFFFF, +0x1C mass, +0x20 1 / mass,
///   +0x24 angular inertia vec3, +0x30 its inverse, +0x3C gravity scale (2.0; getter vt+0x38 /
///   setter vt+0x44, applied by the collider's vt+0x1C FUN_004DB7C8 as force y += mass · scale · −9.8); kind 3 also +0x90 s16 30, +0x92 s16 (1 = trees:
///   re-deactivated when hit, FUN_003889D0), +0x94 f32 (0.2 lights, −1 trees; FUN_003888C0 writes it into each
///   contact while the instance state +0x2F is 0: the contact's combined elasticity, see ContactElasticity)
/// bound (switch FUN_0046CB28 on the byte at +0x04): +0x08 AABB min, +0x14 max, +0x07 CG flag, +0x20 centroid offset, +0x2C CG offset (used when +0x07 is set), +0x38 radius
///   type 1 capsule (FUN_0047AA98): +0x4C radius, +0x50 cylinder length along Y, +0x54 material id
///   type 2 box (FUN_0046D808, vtable 0x632E80): polygon layout (8 vertices, 6 quads inline at +0x80 / +0xE0); +0x70
///          the box size; +0x1A0 its one material id
///   type 3 convex hull (FUN_004789B8): polygon layout as the city bounds (CityBounds.ReadGeometry)
///   type 16 composite (FUN_004785F8): +0x4C u16 count, +0x50 flags, +0x54 -> bound*[count],
///          +0x5C -> 4 × 3 matrices (48 bytes, row vectors) placing each child (+0x60 / +0x64 the same array here)
/// </code>
/// Only classes with an archetype collide: 9, 10, 19 and 23 in the libraries (street furniture, lights, trees,
/// signs). Light cards, glows and wall lights (classes 0, 1, 2) have none.
/// </summary>
public static class PropPhysics
{
    /// <summary>DAT_006160A4 (s16, never written): the activation scale of non-kind-3 archetypes.</summary>
    public const int DefaultActivationScale = 30;

    /// <summary>Reads a prop type's archetype, or null when it has none.</summary>
    public static PropArchetype? ReadArchetype(byte[] data, int type, Func<uint, int> Reb, string name) =>
        ReadArchetypeAt(data, U32(data, type + 0xBC), type, Reb, name);

    /// <summary>The archetype at pointer <paramref name="w"/> (with the sounds of <paramref name="type"/>), or null.</summary>
    public static PropArchetype? ReadArchetypeAt(byte[] data, uint w, int type, Func<uint, int> Reb, string name)
    {
        if (w == 0) return null;
        int a = Reb(w);
        if (a < 0x80 || a + 0x40 > data.Length) return null;
        int bound = Reb(U32(data, a + 0x0C));
        if (bound < 0x80 || bound + 0x80 > data.Length) return null;
        var shapes = new List<PropShape>();
        AddShapes(data, bound, Matrix4x4.Identity, Reb, shapes, 0);
        int kind = (int)U32(data, a);
        bool staysPut = kind == 3 && a + 0x94 <= data.Length && BinaryPrimitives.ReadInt16LittleEndian(data.AsSpan(a + 0x92)) == 1;
        float? elasticity = kind == 3 && a + 0x98 <= data.Length && F(data, a + 0x94) >= 0 ? F(data, a + 0x94) : null;
        int activation = kind == 3 && a + 0x92 <= data.Length ? BinaryPrimitives.ReadInt16LittleEndian(data.AsSpan(a + 0x90)) : DefaultActivationScale;
        return new PropArchetype(name, kind, F(data, a + 0x1C), V3(data, a + 0x24), data[bound + 7] != 0 ? V3(data, bound + 0x2C) : Vector3.Zero, shapes, staysPut, F(data, a + 0x3C), elasticity, activation, ReadSounds(data, type, Reb), ReadDamping(data, a, kind))
        {
            BoundMin = V3(data, bound + 0x08),
            BoundMax = V3(data, bound + 0x14),
            Centre = V3(data, bound + 0x20),
            Composite = data[bound + 4] == 16,
            TypeFrame = type + 0x64 <= data.Length && U32(data, type + 0x60) != 0,
        };
    }

    /// <summary>The damping of a kind 2 / 3 archetype at <paramref name="a"/> (FUN_004D95B8's layout), or null.</summary>
    public static PropDamping? ReadDamping(byte[] data, int a, int kind)
    {
        if (kind is not (2 or 3) || a + 0x8E > data.Length) return null;
        Vector3? Term(int i) => data[a + 0x88 + i] != 0 ? V3(data, a + 0x40 + 12 * i) : null;
        var d = new PropDamping(Term(0), Term(1), Term(2), Term(3), Term(4), Term(5));
        return d is { LinearC: null, LinearV: null, LinearV2: null, AngularC: null, AngularV: null, AngularV2: null } ? null : d;
    }

    /// <summary>The type's sound records that FUN_00390498 binds (a voice and a name), as <see cref="PropSound"/>.</summary>
    public static IReadOnlyList<PropSound> ReadSounds(byte[] data, int type, Func<uint, int> Reb)
    {
        var list = new List<PropSound>();
        for (int slot = 0; slot < 6; slot++)
        {
            uint p = U32(data, type + 0x34 + 4 * slot);
            if (p == 0) continue;
            int r = Reb(p);
            if (r < 0x80 || r + 0x20 > data.Length) continue;
            uint vp = U32(data, r + 4), np = U32(data, r + 0x1C);
            if (vp == 0 || np == 0) continue;
            int v = Reb(vp), n = Reb(np);
            if (v < 0x80 || v + 0x74 > data.Length || n < 0x80 || n >= data.Length) continue;
            string name = System.Text.Encoding.ASCII.GetString(data, n, Array.IndexOf(data, (byte)0, n) - n);
            float near = F(data, r + 0x10), far = F(data, r + 0x14);
            (near, far) = far < near ? (F(data, v + 0x54), near * 8f) : (MathF.Max(near, 0.25f), far);
            float volume = F(data, r + 8), current = F(data, v + 0x24);
            volume = MathF.Abs(volume - current) >= 0.005f ? Math.Clamp(volume, 0f, 1f) : current;
            float exponent = F(data, r + 0x18);
            exponent = MathF.Abs(exponent - F(data, v + 0x64)) > 0.005f ? exponent : 2f;
            list.Add(new PropSound(slot, name, volume, F(data, r + 0x0C), near, far, exponent));
        }
        return list;
    }

    private static void AddShapes(byte[] data, int bound, Matrix4x4 local, Func<uint, int> Reb, List<PropShape> shapes, int depth)
    {
        switch (data[bound + 4])
        {
            case 1:
                shapes.Add(new PropShape(1, local, null, F(data, bound + 0x4C), F(data, bound + 0x50), U32(data, bound + 0x54)));
                break;
            case 2:
            case 3:
                if (CityBounds.ReadGeometry(data, bound, Reb) is { } g)
                    shapes.Add(data[bound + 4] == 2
                        ? new PropShape(g.Type, local, g with { Materials = [] }, 0, 0, U32(data, bound + 0x1A0))
                        : new PropShape(g.Type, local, g, 0, 0, null));
                break;
            case 16 when depth == 0:
                int count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(bound + 0x4C));
                int array = Reb(U32(data, bound + 0x54)), matrices = Reb(U32(data, bound + 0x5C));
                for (int i = 0; i < count; i++)
                {
                    int child = Reb(U32(data, array + 4 * i));
                    if (child < 0x80 || child + 0x80 > data.Length) continue;
                    int m = matrices + 48 * i;
                    var childLocal = new Matrix4x4(F(data, m), F(data, m + 4), F(data, m + 8), 0, F(data, m + 12), F(data, m + 16), F(data, m + 20), 0,
                        F(data, m + 24), F(data, m + 28), F(data, m + 32), 0, F(data, m + 36), F(data, m + 40), F(data, m + 44), 1);
                    AddShapes(data, child, childLocal * local, Reb, shapes, depth + 1);
                }
                break;
        }
    }

    /// <summary>
    /// World matrix of a placed library instance (class vt+0x24, the vtables FUN_00392D48 installs): classes 9 / 10 /
    /// 11 / 23 / 24 (0x5C32C0) and 5 / 19 / 20 (0x5C4300) a 4 × 3 matrix inline at +0x30; classes 1 / 2 / 15 / 16
    /// (FUN_003977C0) the XYZ Euler angles at +0x20 (FUN_00240040, row vectors) and the position at +0x14. Null for
    /// other classes.
    /// </summary>
    public static Matrix4x4? InstanceWorld(byte[] data, int e, int cls)
    {
        if (cls is 5 or 9 or 10 or 11 or 19 or 20 or 23 or 24)
        {
            int o = e + 0x30;
            return new Matrix4x4(F(data, o), F(data, o + 4), F(data, o + 8), 0, F(data, o + 12), F(data, o + 16), F(data, o + 20), 0,
                F(data, o + 24), F(data, o + 28), F(data, o + 32), 0, F(data, o + 36), F(data, o + 40), F(data, o + 44), 1);
        }
        if (cls is 1 or 2 or 15 or 16)
        {
            float cx = MathF.Cos(F(data, e + 0x20)), sx = MathF.Sin(F(data, e + 0x20));
            float cy = MathF.Cos(F(data, e + 0x24)), sy = MathF.Sin(F(data, e + 0x24));
            float cz = MathF.Cos(F(data, e + 0x28)), sz = MathF.Sin(F(data, e + 0x28));
            return new Matrix4x4(cy * cz, cy * sz, -sy, 0,
                sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy, 0,
                cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy, 0,
                F(data, e + 0x14), F(data, e + 0x18), F(data, e + 0x1C), 1);
        }
        return null;
    }

    /// <summary>
    /// The archetypes of a race prop pack's types (a layout pack: u16 count = capacity at 0x84, 0x80 → an array of type
    /// pointers; else a single-prop pack, 0x80 → the type), each named as its type. A `.rac` banger of that type is a
    /// body at its matrix (race.md "Race props").
    /// </summary>
    public static IReadOnlyList<PropArchetype> ReadPack(byte[] data)
    {
        uint baseAddr = U32(data, 0);
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        ushort count = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(0x84)), capacity = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(0x86));
        var types = new List<int>();
        if (count > 0 && count == capacity && count < 256)
            for (int i = 0; i < count; i++) types.Add(Reb(U32(data, Reb(U32(data, 0x80)) + 4 * i)));
        else types.Add(Reb(U32(data, 0x80)));
        var list = new List<PropArchetype>();
        foreach (int t in types)
        {
            if (t < 0x80 || t + 0xC0 > data.Length) continue;
            int n = Reb(U32(data, t + 8));
            if (n < 0x80 || n >= data.Length) continue;
            string name = System.Text.Encoding.ASCII.GetString(data, n, Array.IndexOf(data, (byte)0, n) - n);
            if (ReadArchetype(data, t, Reb, name) is { } a) list.Add(a);
        }
        return list;
    }

    /// <summary>Every placed library instance whose prop type has an archetype, with the archetypes they use.</summary>
    public static (IReadOnlyList<PropArchetype> Archetypes, IReadOnlyList<PropBody> Bodies) ReadLibrary(byte[] data)
    {
        uint baseAddr = U32(data, 0);
        int Reb(uint p) => (int)(p - baseAddr + 0x80);
        var archetypes = new List<PropArchetype>();
        var byType = new Dictionary<int, int>();
        var bodies = new List<PropBody>();
        for (int k = 0; k < 29; k++)
        {
            int count = BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(0x90 + 4 * k));
            if (count <= 0) continue;
            int array = Reb(U32(data, 0x80 + 0x84 + 4 * k));
            for (int i = 0; i < count; i++)
            {
                int e = Reb(U32(data, array + 4 * i));
                int type = Reb(U32(data, e + 0x0C));
                if (type < 0x80 || type + 0xC0 > data.Length) continue;
                if (!byType.TryGetValue(type, out int index))
                {
                    int n = Reb(U32(data, type + 8));
                    string name = n >= 0x80 && n < data.Length ? System.Text.Encoding.ASCII.GetString(data, n, Array.IndexOf(data, (byte)0, n) - n) : $"0x{type:x}";
                    var arch = ReadArchetype(data, type, Reb, name);
                    index = arch is null ? -1 : archetypes.Count;
                    if (arch is not null) archetypes.Add(arch);
                    byType[type] = index;
                }
                // Classes 11 / 24 share 9 / 10 / 23's contact callbacks (sub-object +0x20 vt entries 18 – 20 →
                // FUN_003888C0 / FUN_003889D0 / FUN_00389FD0). Classes 5 / 20 share 19's level entry (vt+0x5C
                // FUN_00390A08, static; the engine keeps them put). Class 15's FUN_0038D8C0 makes no level object.
                if (k is not (1 or 2 or 5 or 9 or 10 or 11 or 16 or 19 or 20 or 23 or 24)) continue;
                if (index < 0 || InstanceWorld(data, e, k) is not { } world) continue;
                bodies.Add(new PropBody(index, k, i, world, k is 9 or 10 or 11 or 23 or 24 ? ReadParts(e, type) : null));
            }
        }
        return (archetypes, bodies);

        // Instance +0x2E part count, +0x14 → 0x10-byte entries (part type, part archetype); the parent type's
        // *(+0x58)[j] → +0x04 the part's offset.
        IReadOnlyList<PropPart>? ReadParts(int e, int type)
        {
            int n = data[e + 0x2E];
            if (n == 0) return null;
            int list = Reb(U32(data, e + 0x14)), offsets = Reb(U32(data, type + 0x58));
            var parts = new List<PropPart>();
            for (int j = 0; j < n; j++)
            {
                int pt = Reb(U32(data, list + 0x10 * j));
                uint pa = U32(data, list + 0x10 * j + 4);
                if (pt < 0x80 || pt + 0xC0 > data.Length || pa == 0) continue;
                int o = Reb(U32(data, offsets + 4 * j));
                Vector3 offset = o >= 0x80 && o + 0x10 <= data.Length ? V3(data, o + 4) : Vector3.Zero;
                int key = -1 - (int)pa;
                if (!byType.TryGetValue(key, out int index))
                {
                    int pn = Reb(U32(data, pt + 8));
                    string name = pn >= 0x80 && pn < data.Length ? System.Text.Encoding.ASCII.GetString(data, pn, Array.IndexOf(data, (byte)0, pn) - pn) : $"0x{pt:x}";
                    var arch = ReadArchetypeAt(data, pa, pt, Reb, name);
                    index = arch is null ? -1 : archetypes.Count;
                    if (arch is not null) archetypes.Add(arch);
                    byType[key] = index;
                }
                if (index >= 0) parts.Add(new PropPart(index, offset));
            }
            return parts.Count > 0 ? parts : null;
        }
    }

    private static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
    private static float F(byte[] d, int o) => BitConverter.ToSingle(d, o);
    private static Vector3 V3(byte[] d, int o) => new(F(d, o), F(d, o + 4), F(d, o + 8));
}

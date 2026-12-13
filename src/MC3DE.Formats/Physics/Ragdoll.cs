using System.Globalization;
using System.Numerics;

namespace MC3DE.Formats.Physics;

public enum RagdollJoint { None, Ball, Elbow }

/// <summary>One `bound:` block. Bone names are resolved against the creature's skeleton by the game (FUN_0058DEC8).</summary>
public sealed record RagdollBound(
    int Index, RagdollJoint Type, int Link, string? AnchorBone, IReadOnlyList<string> Bones, int Parent,
    Vector3 InitOrient, Vector3 CentOrient, float InitAngle, float CentAngle, float AngleLimit, float Inertia,
    float? Flex, bool Sim, Vector3 Offset);

/// <summary>
/// `.rag` ragdoll setup, the text read by FUN_00446958 (ragdoll.md). The game reads as many `bound:` blocks as the
/// creature object's count (u16 +0x4E of the ragdoll's +0 → +0x0C), so this reader takes every block in the file.
/// Without `anchorBone:` the first `bones:` name is the anchor and the rest the members.
/// </summary>
public sealed record Ragdoll(
    float Flex, float Damping, bool Sim, string? IcsBone, Vector3 IcsOffset, int NumLinks,
    IReadOnlyList<string> FixedBones, IReadOnlyList<RagdollBound> Bounds)
{
    sealed class Cursor(string text)
    {
        readonly string[] t = text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
        int i;
        public bool End => i >= t.Length;
        public string Next() => i < t.Length ? t[i++] : throw new InvalidDataException("rag: unexpected end");
        // FUN_00434010: a required key.
        public void Expect(string key)
        {
            if (Next() != key) throw new InvalidDataException($"rag: expected {key} at token {i - 1}");
        }
        // FUN_004340A0(..., 1): an optional key, taken when it is next.
        public bool Optional(string key)
        {
            if (i < t.Length && t[i] == key) { i++; return true; }
            return false;
        }
        public float F() => float.Parse(Next(), CultureInfo.InvariantCulture);
        public int I() => int.Parse(Next(), CultureInfo.InvariantCulture);
        public Vector3 V() => new(F(), F(), F());
    }

    public static Ragdoll Read(string text)
    {
        var c = new Cursor(text);
        c.Expect("flex:"); var flex = c.F();
        c.Expect("damping:"); var damping = c.F();
        var sim = c.Optional("update:") && c.Next() == "sim";
        string? ics = c.Optional("icsBone:") ? c.Next() : null;
        var icsOffset = c.Optional("icsOffset:") ? c.V() : Vector3.Zero;
        c.Expect("numLinks:"); var links = c.I();
        var fixedBones = new List<string>();
        if (c.Optional("numFixed:"))
        {
            var n = c.I();
            c.Expect("fixedBones:");
            for (var k = 0; k < n; k++) fixedBones.Add(c.Next());
        }
        var bounds = new List<RagdollBound>();
        while (!c.End)
        {
            c.Expect("bound:"); var index = c.I();
            c.Expect("type:"); var typeName = c.Next();
            var type = typeName switch { "none" => RagdollJoint.None, "ball" => RagdollJoint.Ball, "elbow" => RagdollJoint.Elbow,
                _ => throw new InvalidDataException($"rag: joint type {typeName}") };
            var link = -1;
            if (type != RagdollJoint.None) { c.Expect("link:"); link = c.I(); }
            string? anchor = c.Optional("anchorBone:") ? c.Next() : null;
            var bones = new List<string>();
            if (c.Optional("numBones:"))
            {
                var n = c.I();
                c.Expect("bones:");
                if (anchor == null) { anchor = c.Next(); n--; }
                for (var k = 0; k < n; k++) bones.Add(c.Next());
            }
            int parent = -1; Vector3 initOrient = default, centOrient = default, offset = default;
            float initAngle = 0, centAngle = 0, limit = 0, inertia = 0; float? jointFlex = null; var jointSim = false;
            if (type == RagdollJoint.None)
            {
                if (c.Optional("offset:")) offset = c.V();
                if (c.Optional("initOrient:")) initOrient = c.V();
            }
            else
            {
                c.Expect("parent:"); parent = c.I();
                if (type == RagdollJoint.Ball)
                {
                    c.Expect("initOrient:"); initOrient = c.V();
                    c.Expect("centOrient:"); centOrient = c.V();
                }
                else
                {
                    c.Expect("initAngle:"); initAngle = c.F();
                    c.Expect("centAngle:"); centAngle = c.F();
                }
                c.Expect("angleLimit:"); limit = c.F();
                c.Expect("inertia:"); inertia = c.F();
                if (c.Optional("flex:")) jointFlex = c.F();
                if (c.Optional("update:")) jointSim = c.Next() == "sim";
            }
            bounds.Add(new RagdollBound(index, type, link, anchor, bones, parent, initOrient, centOrient, initAngle, centAngle,
                limit, inertia, jointFlex, jointSim, offset));
        }
        return new Ragdoll(flex, damping, sim, ics, icsOffset, links, fixedBones, bounds);
    }
}

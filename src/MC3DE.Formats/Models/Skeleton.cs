using System.Numerics;
using MC3DE.Formats.Text;

namespace MC3DE.Formats.Models;

/// <summary>A skeleton bone with its parent and local offset/rotation.</summary>
public sealed record Bone(int Index, string Name, int Parent, Vector3 Offset, Vector3 Euler);

/// <summary>
/// A .skel: a text hierarchy of bones.
/// <code>
/// Version: 104
/// NumBones n
/// bone0 name { offset x y z  euler x y z  transX ... scaleZ   bone1 child { ... } }
/// </code>
/// </summary>
public sealed class Skeleton
{
    public required IReadOnlyList<Bone> Bones { get; init; }

    public static Skeleton Read(byte[] data) => Read(AgeText.Parse(data));

    public static Skeleton Read(AgeBlock file)
    {
        var r = file.Reader();
        var bones = new List<Bone>();
        while (!r.AtEnd)
        {
            string key = r.Token();
            if (key == "Version:") { r.Token(); continue; }
            if (key == "NumBones") { r.Int(); continue; }
            if (key.StartsWith("bone", StringComparison.Ordinal)) ReadBone(key, r, parent: -1, bones);
        }
        bones.Sort((a, b) => a.Index.CompareTo(b.Index));
        return new Skeleton { Bones = bones };
    }

    private static void ReadBone(string id, AgeReader r, int parent, List<Bone> bones)
    {
        int index = int.Parse(id.AsSpan(4));
        string name = r.Token();
        var b = r.Block().Reader();
        Vector3 offset = default, euler = default;
        var children = new List<(string Id, AgeReader Reader)>();
        while (!b.AtEnd)
        {
            string key = b.Token();
            if (key == "offset") offset = new Vector3(b.Float(), b.Float(), b.Float());
            else if (key == "euler") euler = new Vector3(b.Float(), b.Float(), b.Float());
            else if (key.StartsWith("bone", StringComparison.Ordinal) && key.Length > 4 && char.IsDigit(key[4]))
                ReadBone(key, b, index, bones);
            // channel names (transX ... scaleZ) are ignored
        }
        bones.Add(new Bone(index, name, parent, offset, euler));
    }

    /// <summary>Model-space transform of a bone (parent chain applied).</summary>
    /// <remarks>Euler angles are assumed to be radians applied X, then Y, then Z. All sampled files use zero rotation.</remarks>
    public Matrix4x4 WorldTransform(int index)
    {
        var m = Matrix4x4.Identity;
        for (int i = index; i >= 0 && i < Bones.Count; i = Bones[i].Parent)
        {
            var bone = Bones[i];
            var local = Matrix4x4.CreateRotationX(bone.Euler.X) * Matrix4x4.CreateRotationY(bone.Euler.Y) *
                        Matrix4x4.CreateRotationZ(bone.Euler.Z) * Matrix4x4.CreateTranslation(bone.Offset);
            m *= local;
        }
        return m;
    }
}

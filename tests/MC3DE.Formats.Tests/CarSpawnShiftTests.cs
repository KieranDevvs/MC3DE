using MC3DE.Formats.Archives;
using MC3DE.Formats.Models;

namespace MC3DE.Formats.Tests;

public class CarSpawnShiftTests
{
    [Fact]
    public void Reads_max_z_half_minus_centre_z()
    {
        var d = new byte[0x200];
        BitConverter.GetBytes(0x0680_0000u).CopyTo(d, 0);
        BitConverter.GetBytes(0x0680_0000u + 0x100 - 0x80).CopyTo(d, 0x8C);   // root+0xC → file 0x100
        BitConverter.GetBytes(2.130f).CopyTo(d, 0x100 + 0x1C);
        BitConverter.GetBytes(0.061f).CopyTo(d, 0x100 + 0x28);
        Assert.Equal(1.004f, CarDefinition.ReadSpawnShift(d)!.Value, 3);
    }

    [Fact]
    public void Shift_of_the_350z()
    {
        var path = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets", "vp_350z_04.dat");
        if (!File.Exists(path)) return;
        using var pkg = GameArchive.Open(path);
        var e = pkg.Entries.First(x => x.Name.EndsWith("/vp_350z_04.pck", StringComparison.OrdinalIgnoreCase));
        Assert.Equal(1.004f, CarDefinition.ReadSpawnShift(pkg.Read(e))!.Value, 2);
    }

    [Fact]
    public void Impact_shake_reads_duration_and_amplitude_by_the_field_registration()
    {
        // vehCamShake at root +0x30 (file 0xB0 → 0x100): AmplitudeMin +0x18, DurationMin +0x1C, AmplitudeMax +0x20,
        // DurationMax +0x24 (FUN_002E3F30).
        var d = new byte[0x200];
        BitConverter.GetBytes(0x0680_0000u).CopyTo(d, 0);
        BitConverter.GetBytes(0x0680_0000u + 0x100 - 0x80).CopyTo(d, 0xB0);
        BitConverter.GetBytes(0.2f).CopyTo(d, 0x100 + 0x18);
        BitConverter.GetBytes(0.4f).CopyTo(d, 0x100 + 0x1C);
        BitConverter.GetBytes(0.4f).CopyTo(d, 0x100 + 0x20);
        BitConverter.GetBytes(0.8f).CopyTo(d, 0x100 + 0x24);
        Assert.Equal([0.4f, 0.2f, 0.8f, 0.4f], CarDefinition.ReadImpactShake(d)!);
    }

    [Fact]
    public void Parts_read_each_slot_table_by_part_index()
    {
        // Model object at root +0x08 (file 0x88 → 0x100); node records model +0xDC → +8 (0x44 bytes, name +0xC); node
        // count +0x328; front bumpers +0x2AFC, rear-bumper pairs +0x2E94 (customisation.md "Body parts").
        const uint B = 0x0680_0000;
        var d = new byte[0x4000];
        uint Va(int file) => B + (uint)file - 0x80;
        BitConverter.GetBytes(B).CopyTo(d, 0);
        int m = 0x100, dc = 0x3400, nodes = 0x3500, names = 0x3900;
        BitConverter.GetBytes(Va(m)).CopyTo(d, 0x88);
        BitConverter.GetBytes(Va(dc)).CopyTo(d, m + 0xDC);
        BitConverter.GetBytes(Va(nodes)).CopyTo(d, dc + 8);
        BitConverter.GetBytes(8).CopyTo(d, m + 0x328);
        string[] n = ["", "bumpf_stk", "bumf1_kam", "exst0", "exst1"];
        for (int k = 1; k < n.Length; k++)
        {
            System.Text.Encoding.ASCII.GetBytes(n[k]).CopyTo(d, names + 0x20 * k);
            BitConverter.GetBytes(Va(names + 0x20 * k)).CopyTo(d, nodes + k * 0x44 + 0xC);
        }
        BitConverter.GetBytes(1).CopyTo(d, m + 0x2AFC);
        BitConverter.GetBytes(-1).CopyTo(d, m + 0x2AFC + 4);
        BitConverter.GetBytes(2).CopyTo(d, m + 0x2AFC + 8);
        BitConverter.GetBytes(3).CopyTo(d, m + 0x2E94);
        BitConverter.GetBytes(4).CopyTo(d, m + 0x2E94 + 4);
        var parts = CarDefinition.ReadParts(d);
        Assert.Equal([("FrontBumperIdx", 0, "bumpf_stk"), ("FrontBumperIdx", 2, "bumf1_kam"), ("RearBumperIdx", 0, "exst0"), ("RearBumperIdx", 0, "exst1")], parts);
    }

    [Fact]
    public void Mesh_lod_bones_give_each_descriptor_mesh_its_level_and_bone()
    {
        // Lodgroup block (+0x1C = 9999) pointing at three descriptors { u16 2, u16 count, tag, headers, names, bones }.
        const uint B = 0x0680_0000;
        var d = new byte[0x1000];
        uint Va(int file) => B + (uint)file - 0x80;
        BitConverter.GetBytes(B).CopyTo(d, 0);
        int lod = 0x100;
        int[] desc = [0x200, 0x240, 0x280];
        for (int i = 0; i < 3; i++) BitConverter.GetBytes(Va(desc[i])).CopyTo(d, lod + 4 * i);
        BitConverter.GetBytes(9999f).CopyTo(d, lod + 0x1C);
        void Desc(int at, int names, int bones, (string Name, int Bone)[] meshes)
        {
            BitConverter.GetBytes((ushort)2).CopyTo(d, at);
            BitConverter.GetBytes((ushort)meshes.Length).CopyTo(d, at + 2);
            BitConverter.GetBytes(Va(names)).CopyTo(d, at + 12);
            BitConverter.GetBytes(Va(bones)).CopyTo(d, at + 16);
            for (int i = 0; i < meshes.Length; i++)
            {
                int text = names + 0x40 + 0x20 * i;
                System.Text.Encoding.ASCII.GetBytes(meshes[i].Name).CopyTo(d, text);
                BitConverter.GetBytes(Va(text)).CopyTo(d, names + 4 * i);
                BitConverter.GetBytes((uint)meshes[i].Bone).CopyTo(d, bones + 4 * i);
            }
        }
        Desc(desc[0], 0x400, 0x380, [("shell_h.mesh", 0), ("lonsht1_dub_300c.mesh", 19)]);
        Desc(desc[1], 0x600, 0x3A0, [("lonsht1_dub_300c_m.mesh", 19)]);
        Desc(desc[2], 0x800, 0x3C0, []);
        var map = CarDefinition.MeshLodBones(d);
        Assert.Equal((0, 19), map["lonsht1_dub_300c.mesh"]);
        Assert.Equal((1, 19), map["lonsht1_dub_300c_m.mesh"]);
        Assert.Equal((0, 0), map["shell_h.mesh"]);
    }

    [Fact]
    public void A_switch_shader_takes_sub_shader_zero_and_appends_the_others()
    {
        // Shader table { vtable 0x7A1138, ptr table, u16 count }; entry 1 a hood switch (class 0x22 at +4, sub-shaders
        // +0x30, count +0x38, variable +0x3C; FUN_003B6158), each sub-shader naming its template at +0x28.
        const uint B = 0x0680_0000;
        var d = new byte[0x1000];
        uint Va(int file) => B + (uint)file - 0x80;
        BitConverter.GetBytes(B).CopyTo(d, 0);
        BitConverter.GetBytes(CarDefinition.ShaderTableVtable).CopyTo(d, 0x100);
        BitConverter.GetBytes(Va(0x200)).CopyTo(d, 0x104);
        BitConverter.GetBytes((ushort)2).CopyTo(d, 0x108);
        int plain = 0x300, sw = 0x400, carpaint = 0x500, carbon = 0x600, arr = 0x700;
        void Named(int obj, string t, int at)
        {
            System.Text.Encoding.ASCII.GetBytes(t).CopyTo(d, at);
            BitConverter.GetBytes(Va(at)).CopyTo(d, obj + 0x28);
        }
        Named(plain, "chrome.shadert", 0x800);
        Named(carpaint, "carpaint.shadert", 0x840);
        Named(carbon, "carbon_fiber.shadert", 0x880);
        BitConverter.GetBytes(Va(plain)).CopyTo(d, 0x200);
        BitConverter.GetBytes(Va(sw)).CopyTo(d, 0x204);
        BitConverter.GetBytes(0x22u).CopyTo(d, sw + 4);
        BitConverter.GetBytes(Va(arr)).CopyTo(d, sw + 0x30);
        BitConverter.GetBytes(2u).CopyTo(d, sw + 0x38);
        d[sw + 0x3C] = 31;
        BitConverter.GetBytes(Va(carpaint)).CopyTo(d, arr);
        BitConverter.GetBytes(Va(carbon)).CopyTo(d, arr + 4);
        var t = CarDefinition.ShaderTableObjects(d)!.Value;
        Assert.Equal([plain, carpaint, carbon], t.Objects.Select(o => o ?? -1));
        Assert.Equal((1, 31), (t.Switches.Single().Index, t.Switches.Single().Variable));
        Assert.Equal([1, 2], t.Switches.Single().Subs);
    }
}

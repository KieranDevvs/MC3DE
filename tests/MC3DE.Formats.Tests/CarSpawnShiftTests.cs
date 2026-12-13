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
}

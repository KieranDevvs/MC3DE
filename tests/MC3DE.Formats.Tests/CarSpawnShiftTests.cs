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
}

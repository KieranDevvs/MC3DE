using MC3DE.Formats.Vehicles;

namespace MC3DE.Formats.Tests;

public class VehiclePhysicsTests
{
    [Fact]
    public void Reads_stock_and_max_tunes_through_root_pointers()
    {
        // Pack image: word 0 = address of offset 0x80. Root +0xB4/+0xB8 -> car-sim tunes, +0x5C -> engine block.
        const uint base0 = 0x06800000;
        var d = new byte[0x400];
        void U32(int o, uint v) => BitConverter.TryWriteBytes(d.AsSpan(o), v);
        void F(int o, float v) => BitConverter.TryWriteBytes(d.AsSpan(o), v);
        uint Addr(int off) => (uint)(off - 0x80) + base0;
        U32(0, base0);
        foreach (var (root, tune, mass) in new[] { (0xB4, 0x100, 1420f), (0xB8, 0x200, 1500f) })
        {
            U32(root, Addr(tune));
            U32(tune, VehiclePhysics.CarSimTag);
            F(tune + 0x24, mass);
            U32(tune + 0x50, 2);
            U32(tune + 0x5C, Addr(0x300));
        }
        F(0x300 + 0x04, 695f);
        var p = VehiclePhysics.Read(d)!;
        var stock = (Dictionary<string, object>)p["Stock"];
        Assert.Equal(1420f, stock["Mass"]);
        Assert.Equal(2, stock["DrivetrainType"]);
        Assert.Equal(695f, ((Dictionary<string, object>)stock["Engine"])["MaxHorsePower"]);
        Assert.Equal(1500f, ((Dictionary<string, object>)p["Max"])["Mass"]);
    }
}

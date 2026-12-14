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

    [Fact]
    public void Reads_the_stuck_watch_tune_at_root_0x94()
    {
        // vehStuck (pack root +0x14, image offset 0x94): tag, then TimeThresh +0x0C .. StuckMinDropRetriggerTime +0x28.
        const uint base0 = 0x06800000;
        var d = new byte[0x400];
        void U32(int o, uint v) => BitConverter.TryWriteBytes(d.AsSpan(o), v);
        void F(int o, float v) => BitConverter.TryWriteBytes(d.AsSpan(o), v);
        uint Addr(int off) => (uint)(off - 0x80) + base0;
        U32(0, base0);
        U32(0xB4, Addr(0x100));
        U32(0xB8, Addr(0x100));
        U32(0x100, VehiclePhysics.CarSimTag);
        U32(0x94, Addr(0x200));
        U32(0x200, VehiclePhysics.StuckTag);
        F(0x200 + 0x10, 3.5f);
        F(0x200 + 0x18, 1.05f);
        F(0x200 + 0x28, 5f);
        var stuck = (Dictionary<string, object>)VehiclePhysics.Read(d)!["Stuck"];
        Assert.Equal(3.5f, stuck["PosThresh"]);
        Assert.Equal(1.05f, stuck["Turn"]);
        Assert.Equal(5f, stuck["StuckMinDropRetriggerTime"]);
    }
    [Fact]
    public void Reads_the_zone_handling_block_at_root_0x44()
    {
        // Pack root +0x44 (image offset 0xC4), tag 0x7A1C78: CenterOfMass +0x0C, SSSValue +0x18 .. LeanRate +0x50.
        const uint base0 = 0x06800000;
        var d = new byte[0x400];
        void U32(int o, uint v) => BitConverter.TryWriteBytes(d.AsSpan(o), v);
        void F(int o, float v) => BitConverter.TryWriteBytes(d.AsSpan(o), v);
        uint Addr(int off) => (uint)(off - 0x80) + base0;
        U32(0, base0);
        U32(0xB4, Addr(0x100));
        U32(0xB8, Addr(0x100));
        U32(0x100, VehiclePhysics.CarSimTag);
        U32(0xC4, Addr(0x200));
        U32(0x200, VehiclePhysics.ZoneHandlingTag);
        F(0x200 + 0x10, 0.25f);
        F(0x200 + 0x18, 0.9f);
        F(0x200 + 0x50, 7f);
        var z = (Dictionary<string, object>)VehiclePhysics.Read(d)!["ZoneHandling"];
        Assert.Equal(0.25f, ((float[])z["CenterOfMass"])[1]);
        Assert.Equal(0.9f, z["SSSValue"]);
        Assert.Equal(7f, z["LeanRate"]);
    }
}

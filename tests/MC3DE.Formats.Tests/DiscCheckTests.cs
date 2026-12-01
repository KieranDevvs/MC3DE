using MC3DE.Formats.Archives;

namespace MC3DE.Formats.Tests;

public class DiscCheckTests
{
    [Fact]
    public void Boot_executable_is_read_from_system_cnf()
    {
        Assert.Equal("SLES_537.17", DiscCheck.BootExecutable("BOOT2 = cdrom0:\\SLES_537.17;1\r\nVER = 1.01\r\nVMODE = PAL\r\n"));
        Assert.Null(DiscCheck.BootExecutable("VER = 1.00\n"));
    }

    [Fact]
    public void Other_regions_are_rejected_with_a_message()
    {
        string? Check(string cnf) => DiscCheck.Problem(cnf, _ => [1, 2, 3]);
        Assert.Contains("NTSC-U", Check("BOOT2 = cdrom0:\\SLUS_123.45;1"));
        Assert.Contains("NTSC-J", Check("BOOT2 = cdrom0:\\SLPM_123.45;1"));
        Assert.Contains("different PAL", Check("BOOT2 = cdrom0:\\SLES_500.00;1"));
        Assert.Contains("not a PlayStation 2", DiscCheck.Problem(null, _ => null));
        // Right name, wrong bytes: a different build.
        Assert.Contains("different build", Check("BOOT2 = cdrom0:\\SLES_537.17;1"));
    }

    [GameFact]
    public void Extracted_disc_passes_the_check()
    {
        string cnf = File.ReadAllText(GameData.PathOf("SYSTEM.CNF"));
        Assert.Null(DiscCheck.Problem(cnf, name => File.Exists(GameData.PathOf(name)) ? File.ReadAllBytes(GameData.PathOf(name)) : null));
    }
}

public class IpuTests
{
    [GameFact]
    public void Every_ipu_still_decodes_to_512x448()
    {
        using var assets = MC3DE.Formats.Archives.GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        var files = assets.Entries.Where(e => e.Name.EndsWith(".ipu")).DistinctBy(e => e.Name).ToList();
        Assert.Equal(18, files.Count);
        foreach (var e in files)
        {
            var (w, h, rgba) = MC3DE.Formats.Imaging.Ipu.Decode(assets.Read(e));
            Assert.Equal((512, 448), (w, h));
            Assert.Equal(512 * 448 * 4, rgba.Length);
        }
    }
}

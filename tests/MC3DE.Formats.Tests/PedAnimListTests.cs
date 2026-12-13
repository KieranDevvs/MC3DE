using MC3DE.Formats.Animation;

namespace MC3DE.Formats.Tests;

public class PedAnimListTests
{
    static readonly string Assets = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "out", "assets");

    [Fact]
    public void Parses_rows_and_flags()
    {
        var r = PedAnimList.ReadCal("AnimationType\tAnimation File\tTransformed\tLoop\tLateral\r\nwalk\tSDmped01_walk01\tyes\tyes\tno\r\n\r\n");
        Assert.Equal(new PedAnimEntry("walk", "SDmped01_walk01", true, true, false), Assert.Single(r));
        Assert.Equal(["mped01", "fped01"], PedAnimList.ReadGroup("AnimationGroup\r\nmped01\r\nfped01\r\n"));
    }

    [Fact]
    public void Every_city_list_names_existing_clips_on_its_skeleton()
    {
        var tune = Path.Combine(Assets, "tune", "ped");
        if (!Directory.Exists(tune)) return;
        var clips = Directory.EnumerateFiles(Path.Combine(Assets, "ped", "anim"), "*.anim")
            .ToDictionary(f => Path.GetFileNameWithoutExtension(f), StringComparer.OrdinalIgnoreCase);
        var cities = Directory.GetDirectories(tune);
        Assert.Equal(5, cities.Length);
        foreach (var city in cities)
            foreach (var group in Directory.GetFiles(city, "*.cagl"))
                foreach (var cal in PedAnimList.ReadGroup(File.ReadAllText(group)))
                {
                    var rows = PedAnimList.ReadCal(File.ReadAllText(Path.Combine(city, cal + ".cal")));
                    // Pedestrians (mped01 / fped01): 23 slots on the 22-bone, 69-channel skeleton; race starters: 8 slots
                    // on the rider's 34-bone, 105-channel skeleton (the starters are rider.ppf slots).
                    var starter = cal.StartsWith("racestarter");
                    Assert.Equal(starter ? 8 : 23, rows.Count);
                    foreach (var row in rows)
                        Assert.Equal(starter ? 105 : 69, Anim.Read(File.ReadAllBytes(clips[row.File])).Channels);
                }
    }
}

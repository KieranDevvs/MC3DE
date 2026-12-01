using System.Numerics;
using MC3DE.Formats.Models;
using Xunit;

namespace MC3DE.Formats.Tests;

public class CityColourTableTests
{
    [Fact]
    public void UnitScalesKeepColours()
    {
        var source = new[] { new Vector4(0.922f, 0.812f, 0.667f, 1), new Vector4(0.369f, 0.369f, 0.369f, 0), new Vector4(1, 1, 1, 1), new Vector4(0.2f, 0.9f, 0.4f, 1) };
        var output = CityColourTable.Apply(source, 1, 1, 1);
        for (int i = 0; i < source.Length; i++)
            Assert.True(Vector4.Distance(source[i], output[i]) < 1e-5f, $"{i}: {output[i]}");
    }

    [Fact]
    public void SaturationAndValueScale()
    {
        // Pure red at half saturation and 0.8 value: (0.8, 0.4, 0.4).
        var output = CityColourTable.Apply([new Vector4(1, 0, 0, 1)], 1, 0.5f, 0.8f);
        Assert.True(Vector4.Distance(new Vector4(0.8f, 0.4f, 0.4f, 1), output[0]) < 1e-5f, output[0].ToString());
        // Grey has no hue or saturation: only the value scales (capped at 1).
        Assert.Equal(new Vector4(0.5f, 0.5f, 0.5f, 0), CityColourTable.Apply([new Vector4(0.25f, 0.25f, 0.25f, 0)], 1, 1, 2)[0]);
        Assert.Equal(new Vector4(1, 1, 1, 1), CityColourTable.Apply([new Vector4(0.75f, 0.75f, 0.75f, 1)], 1, 1, 2)[0]);
    }

    [Fact]
    public void ReadsHsvFromParFileIo()
    {
        var hsv = CityColourTable.ReadHsv("parFileIO {\n  Brightness 0.297996 \n  Hue 0.949985 \n  Saturation 0.699959\n  Value 0.999979\n}");
        Assert.Equal((0.949985f, 0.699959f, 0.999979f), hsv);
    }
}

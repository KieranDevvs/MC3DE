using MC3DE.Formats.Archives;

namespace MC3DE.Formats.Tests;

public class DaveNameDecoderTests
{
    /// <summary>Packs codes the way the game's tools did: 6 bits each, LSB-first.</summary>
    private static byte[] Pack(params int[] codes)
    {
        var bytes = new byte[(codes.Length * 6 + 7) / 8 + 2];
        for (int i = 0; i < codes.Length; i++)
            for (int b = 0; b < 6; b++)
                if ((codes[i] >> b & 1) != 0)
                    bytes[(i * 6 + b) / 8] |= (byte)(1 << (i * 6 + b) % 8);
        return bytes;
    }

    private static int[] Codes(string s) => [.. s.Select(c => DaveNameDecoder.Alphabet.IndexOf(c)), 0];

    [Fact]
    public void Decodes_plain_name()
    {
        Assert.Equal("anim/bike.anim", DaveNameDecoder.Decode(Pack(Codes("anim/bike.anim")), 0, null));
    }

    [Fact]
    public void Decodes_prefix_from_previous_name()
    {
        // prefix length 10 = (58 - 56) | (1 << 3): code0 = 58, code1 = 1
        int[] codes = [58, 1, .. Codes("c.anim")];
        Assert.Equal("anim/a_mtoc.anim", DaveNameDecoder.Decode(Pack(codes), 0, "anim/a_mtoa.anim"));
    }

    [Fact]
    public void Prefix_on_first_entry_is_rejected()
    {
        Assert.Throws<InvalidDataException>(() => DaveNameDecoder.Decode(Pack(60, 0, 0), 0, null));
    }
}

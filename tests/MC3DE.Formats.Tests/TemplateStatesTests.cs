using MC3DE.Formats.Models;

namespace MC3DE.Formats.Tests;

public class TemplateStatesTests
{
    private const string AmbientBody = "inputs\n0 TEXTURE color\nendinputs\n#if PS2\nps2microcode cpv_distort_vtx_dc\nlighting dir\ntexture %0\ntexcombine modulate\ncolorwrite rgba\nalpharef 0\nalphafunc always\nps2blend Cd Cs 0 As 0\n#else\ntexture %0\n#endif\n";

    /// <summary>The ps2blend operands fall back to the first keyword (Cs / As) when a word matches nothing (FUN_002AFFE0).</summary>
    [Fact]
    public void Ps2blend_operands_fall_back_like_the_game_parser()
    {
        var s = TemplateStates.Parse(AmbientBody);
        Assert.Equal((TemplateStates.Colour.Cd, TemplateStates.Colour.Cs, TemplateStates.Alpha.As, TemplateStates.Colour.Cs, 0), s.Blend);
        Assert.Equal("always", s.AlphaFunc);
        Assert.True(s.IsOpaque(vertexAlphaZero: true));
        Assert.False(s.IsOpaque(vertexAlphaZero: false));
    }

    [Fact]
    public void Overwrite_blend_is_opaque_and_normal_blends_are_not()
    {
        Assert.True(TemplateStates.Parse("#if PS2\ntexcombine modulate\nps2blend 0 0 As Cs 0\nalphafunc always\n#else\n").IsOpaque(false));
        Assert.False(TemplateStates.Parse("#if PS2\ntexcombine modulate\nblendset normal\nalphafunc always\n#else\n").IsOpaque(true));
        Assert.False(TemplateStates.Parse("#if PS2\nps2blend 0 0 As Cs 0\nalphafunc always\nnextpass\nps2blend Cs 0 As Cd 0\n#else\n").IsOpaque(false));
        Assert.False(TemplateStates.Parse("#if PS2\nps2blend 0 0 As Cs 0\nalphafunc greater\n#else\n").IsOpaque(false));
    }
}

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

    /// <summary>The compiled state stream of FUN_002B0AC0: ids and values as the parser writes them (R-08).</summary>
    [Fact]
    public void First_pass_states_compile_like_the_game_parser()
    {
        // train_inside.shadert's PS2 section.
        var inside = TemplateStates.Parse("#if PS2\nps2microcode builtin\nlighting none\ncull back\ntexture %0\nps2blend 0 0 As Cs 0\ncolorwrite rgba\nalpharef 5\nalphafunc greater\nfailalpha depthonly\n#else\n");
        Assert.Equal(new Dictionary<int, int> { [0] = 2, [3] = 0x10000 | 2 | 2 << 2 | 0 << 4 | 0 << 6, [4] = 6, [5] = 5, [9] = 0xF, [12] = 2 }, inside.States);
        // ambient_wheel: `failalpha rgbOnly` matches case-insensitively (FUN_00432850).
        var wheel = TemplateStates.Parse("#if PS2\nblendset normal\ncolorwrite rgb\nalpharef 0\nalphafunc greater\nfailalpha rgbOnly\n#else\n");
        Assert.Equal(new Dictionary<int, int> { [3] = 0, [4] = 6, [5] = 0, [9] = 7, [12] = 3 }, wheel.States);
        // Unmatched words take the list's first value (FUN_002AFFE0); booleans 0 / off → 0.
        var odd = TemplateStates.Parse("#if PS2\nalphafunc sometimes\ncull sideways\ndepthwrite off\nalphablend 1\ncolorwrite a\n#else\n");
        Assert.Equal(new Dictionary<int, int> { [0] = 0, [4] = 7, [7] = 0, [9] = 8, [11] = 1 }, odd.States);
        // Only the first pass.
        Assert.Equal(new Dictionary<int, int> { [3] = 0 }, TemplateStates.Parse("#if PS2\nblendset normal\nnextpass\nblendset add\n#else\n").States);
    }

    /// <summary>The class-2 templates' states over each city slot's (city.md "Class-2 templates", R-08).</summary>
    [Fact]
    public void City_template_passes_follow_the_slot_states()
    {
        Assert.Equal(CityPass.TemplateCutout, ModelLoader.TemplatePass(3, CityPass.Opaque));
        Assert.Equal(CityPass.TemplateCutoutBlend, ModelLoader.TemplatePass(3, CityPass.Blend));
        Assert.Equal(CityPass.TemplateCutoutDecal, ModelLoader.TemplatePass(3, CityPass.Decal));
        Assert.Equal(CityPass.TemplateDecalBlend, ModelLoader.TemplatePass(5, CityPass.Decal));
        Assert.Equal(CityPass.TemplateDecal, ModelLoader.TemplatePass(6, CityPass.Decal));
        // doublesided_prop's cull none is the slots' own; the sky keeps its slot.
        Assert.Null(ModelLoader.TemplatePass(8, CityPass.Blend));
        Assert.Null(ModelLoader.TemplatePass(8, CityPass.Opaque));
        Assert.Null(ModelLoader.TemplatePass(5, CityPass.Sky));
    }
}

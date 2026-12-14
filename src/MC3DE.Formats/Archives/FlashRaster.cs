namespace MC3DE.Formats.Archives;

/// <summary>
/// A static preview of a Flash pack frame (docs/formats/flash.md): the display list built from a sprite's frame
/// records (by depth), shapes drawn as the game's shape draw FUN_0020F1B8 does — fills as triangle fans, solid,
/// gradient (per-vertex colours, interpolated) or bitmap (normalised UVs through the fill matrix), strokes as widened
/// segments — through each instance's matrix and colour transform, alpha blended into an RGBA canvas.
/// Not modelled (no ActionScript): edit text, buttons, clip depths, vector glyph outlines, the texture filter (nearest).
/// </summary>
public sealed class FlashRaster
{
    private readonly FlashPack _pack;
    private readonly Dictionary<int, FlashBitmap> _bitmaps = new();
    private readonly Dictionary<uint, FlashCharacter> _byAddress;
    private readonly Dictionary<int, FlashCharacter> _byId;
    public int Width { get; }
    public int Height { get; }
    public byte[] Rgba { get; }

    public FlashRaster(FlashPack pack, int width, int height)
    {
        _pack = pack;
        Width = width;
        Height = height;
        Rgba = new byte[width * height * 4];
        _byAddress = pack.Characters.ToDictionary(c => c.Address);
        _byId = pack.Characters.ToDictionary(c => c.Id);
    }

    /// <summary>The identity matrix (a, b, c, d, tx, ty): x' = a·x + c·y + tx, y' = b·x + d·y + ty.</summary>
    public static readonly float[] Identity = [1, 0, 0, 1, 0, 0];

    private static float[] Mul(float[] p, float[] l) =>
    [
        p[0] * l[0] + p[2] * l[1], p[1] * l[0] + p[3] * l[1],
        p[0] * l[2] + p[2] * l[3], p[1] * l[2] + p[3] * l[3],
        p[0] * l[4] + p[2] * l[5] + p[4], p[1] * l[4] + p[3] * l[5] + p[5],
    ];

    /// <summary>The display list of a sprite (or the root) after frames 0..frame: depth → (character id, matrix,
    /// colour transform). Records apply in order; a place with id 0xFFFF modifies the entry at its depth.</summary>
    public SortedDictionary<int, (int Id, float[] Matrix, byte[]? Cx)> DisplayList(uint sprite, int frame)
    {
        var list = new SortedDictionary<int, (int, float[], byte[]?)>();
        var frames = _pack.Frames(sprite);
        for (int f = 0; f <= frame && f < frames.Count; f++)
            foreach (var r in frames[f])
            {
                if (r.Kind is 0 or 1)
                {
                    var p = _pack.Place(r.Address);
                    if (p.CharacterId < 0)
                    {
                        if (list.TryGetValue(p.Depth, out var e))
                            list[p.Depth] = (e.Item1, p.Matrix ?? e.Item2, p.ColorTransform ?? e.Item3);
                    }
                    else list[p.Depth] = (p.CharacterId, p.Matrix ?? Identity, p.ColorTransform);
                }
                else if (r.Kind == 2)
                    list.Remove(_pack.U16(r.Address + 2));
            }
        return list;
    }

    /// <summary>Draws a sprite's (or the root's) frame with `world` as its matrix; frame −1 = its last frame, which
    /// the nested sprites then use too (a settled preview of fade-ins), else nested sprites draw their frame 0.</summary>
    public void DrawSprite(uint sprite, int frame, float[] world, List<byte[]> cxs, int nesting = 0)
    {
        if (nesting > 16) return;
        bool last = frame < 0;
        if (last) frame = _pack.U16(sprite + 8) - 1;
        foreach (var (_, (id, m, cx)) in DisplayList(sprite, frame))
        {
            if (!_byId.TryGetValue(id, out var c)) continue;
            var w = Mul(world, m);
            var chain = cx is null ? cxs : [cx, .. cxs];
            switch (c.Kind)
            {
                case 1: DrawShape(c.Address, w, chain); break;
                case 2: DrawSprite(c.Address, last ? -1 : 0, w, chain, nesting + 1); break;
                case 6: DrawText(c.Address, w, chain); break;
                case 3: DrawButton(c.Address, w, chain); break;
                case 7: DrawEditText(c.Address, w, chain); break;
            }
        }
    }

    private float _alphaMul = 1;

    /// <summary>FUN_0020E2D8: `own` concatenated with `parent` (multipliers multiply, 64 = 1.0; adds:
    /// parent.add + parent.mul · own.add >> 6).</summary>
    public static byte[] Concat(byte[] own, byte[] parent)
    {
        var o = new byte[8];
        for (int k = 0; k < 4; k++)
        {
            o[k] = (byte)(sbyte)(((sbyte)own[k] * (sbyte)parent[k]) >> 6);
            o[4 + k] = (byte)(sbyte)((sbyte)parent[4 + k] + (sbyte)((sbyte)parent[k] * (sbyte)own[4 + k] >> 6));
        }
        return o;
    }

    /// <summary>Draws a player's clip tree as FUN_0020D3D0 composes it: world = scale (`_xscale`, `_yscale` / 100) ·
    /// rotation (`_rotation`: cos, sin, −sin, cos) · (`_x`, `_y`) · place matrix · parent's world (the left factor
    /// applied first); colour transform = place ∘ parent's, its alpha multiplier × the parent's alpha byte / 255 and
    /// its R / G / B multipliers × the parent's `textColor` B / G / R bytes / 255; leaves draw with their own alpha byte.</summary>
    public void DrawClip(FlashClip c, float[]? parentWorld = null, byte[]? parentCx = null, byte parentAlpha = 255, int parentColor = 0xFFFFFF, int nesting = 0)
    {
        if (nesting > 32) return;
        parentWorld ??= Identity;
        parentCx ??= [64, 64, 64, 64, 0, 0, 0, 0];
        float rad = c.Rotation * 0.017453292f;
        float[] s = [c.XScale / 100f, 0, 0, c.YScale / 100f, 0, 0];
        float[] r = [MathF.Cos(rad), MathF.Sin(rad), -MathF.Sin(rad), MathF.Cos(rad), 0, 0];
        float[] t = [1, 0, 0, 1, c.X, c.Y];
        var world = Mul(parentWorld, Mul(c.Place, Mul(t, Mul(r, s))));
        var cx = Concat(c.PlaceCx, parentCx);
        cx[3] = (byte)(sbyte)((sbyte)cx[3] * parentAlpha / 0xFF);
        cx[0] = (byte)(sbyte)((sbyte)cx[0] * (parentColor & 0xFF) / 0xFF);
        cx[1] = (byte)(sbyte)((sbyte)cx[1] * ((parentColor >> 8) & 0xFF) / 0xFF);
        cx[2] = (byte)(sbyte)((sbyte)cx[2] * ((parentColor >> 16) & 0xFF) / 0xFF);
        if (c.Children.Count > 0)
        {
            // FUN_0020D3D0 skips clips whose placed bit (+0x6C bit 5) is clear.
            foreach (var child in c.Children.Values.Where(x => x.Placed)) DrawClip(child, world, cx, c.Alpha, c.TextColor, nesting + 1);
            return;
        }
        _alphaMul = c.Alpha / 255f;
        List<byte[]> chain = [cx];
        switch (c.Character.Kind)
        {
            case 1: DrawShape(c.Character.Address, world, chain); break;
            case 3: DrawButton(c.Character.Address, world, chain); break;
            case 6: DrawText(c.Character.Address, world, chain); break;
            case 7: DrawEditText(c.Character.Address, world, chain); break;
        }
        _alphaMul = 1;
    }

    /// <summary>FUN_0020E458 for each colour transform from the innermost: c' = clamp(((c · mul) >> 8 + add) · 4).</summary>
    private static uint Transform(uint rgba, List<byte[]> cxs)
    {
        foreach (var cx in cxs)
        {
            uint o = 0;
            for (int k = 0; k < 4; k++)
            {
                int c = (int)(rgba >> (8 * k)) & 0xFF;
                int v = (((c * (sbyte)cx[k]) >> 8) + (sbyte)cx[4 + k]) * 4;
                o |= (uint)Math.Clamp(v, 0, 255) << (8 * k);
            }
            rgba = o;
        }
        return rgba;
    }

    private void DrawShape(uint shape, float[] world, List<byte[]> cxs)
    {
        var p = _pack;
        uint fills = p.U32(shape + 0x08), lines = p.U32(shape + 0x0C), cmd = p.U32(shape + 0x10);
        uint fill = 0, lineColor = 0xFFFFFFFF;
        int lineWidth = 20;
        for (int guard = 0; guard < 1 << 20 && cmd != 0; guard++)
        {
            short op = p.S16(cmd);
            cmd += 2;
            switch (op)
            {
                case 0: return;
                case 1:
                {
                    int n = p.S16(cmd);
                    cmd += 2;
                    for (int i = 0; i + 1 < n; i++)
                        Segment(p.S16(cmd + (uint)(4 * i)), p.S16(cmd + (uint)(4 * i + 2)), p.S16(cmd + (uint)(4 * i + 4)), p.S16(cmd + (uint)(4 * i + 6)), lineWidth, Transform(lineColor, cxs), world);
                    cmd += (uint)(4 * n);
                    break;
                }
                case 2:
                {
                    int n = p.S16(cmd);
                    cmd += 2;
                    var pts = new (short X, short Y)[n];
                    for (int i = 0; i < n; i++) pts[i] = (p.S16(cmd + (uint)(4 * i)), p.S16(cmd + (uint)(4 * i + 2)));
                    cmd += (uint)(4 * n);
                    Fan(pts, fill, world, cxs);
                    break;
                }
                case 3: cmd += 4; break;
                case 4:
                {
                    int i = p.S16(cmd);
                    cmd += 2;
                    if (i != 0) fill = fills + (uint)(0x28 * (i - 1));
                    break;
                }
                case 5:
                {
                    int i = p.S16(cmd);
                    cmd += 2;
                    if (i != 0)
                    {
                        uint l = lines + (uint)(8 * (i - 1));
                        lineWidth = p.U16(l);
                        lineColor = p.U32(l + 4);
                    }
                    break;
                }
            }
        }
    }

    private readonly Dictionary<uint, FlashBitmap> _textures = new();

    /// <summary>Static text (kind 6; draw vt+0x0C FUN_00210820): the text matrix (+0x08, six floats) after the
    /// instance's, then the u16 record stream at +0x20: 1 font id + height (twips; scale = height / 20480 per em unit),
    /// 2 the colour (two u16 halves), 3 y and 4 x (twips → em units: v · 1024 / height), 5 n glyphs as (index, advance):
    /// each a quad from the font page of that height (FUN_00210258: page +0x04 12-byte records {u8 u, v, w, h in the
    /// 128-texel page texture; s16 left, top, right, bottom in em units}, the texture from page +0x00 by the byte map
    /// +0x0C) at (x, y), x += advance · 1024 / height; 0 ends; other values are skipped. Without a page of that height
    /// the game draws the font's vector outlines as hairlines (FUN_00210480), which this preview skips.</summary>
    private void DrawText(uint text, float[] world, List<byte[]> cxs)
    {
        var p = _pack;
        var w = Mul(world, [p.F32(text + 8), p.F32(text + 12), p.F32(text + 16), p.F32(text + 20), p.F32(text + 24), p.F32(text + 28)]);
        uint r = p.U32(text + 0x20);
        uint font = 0, color = 0xFFFFFFFF;
        int height = 0, x = 0, y = 0;
        float scale = 0;
        for (int guard = 0; guard < 1 << 16 && r != 0; guard++)
        {
            int op = p.U16(r);
            r += 2;
            switch (op)
            {
                case 0: return;
                case 1:
                    font = _byId.TryGetValue(p.S16(r), out var fc) && fc.Kind == 5 ? fc.Address : 0;
                    height = p.S16(r + 2);
                    scale = height / 20480f;
                    r += 4;
                    break;
                case 2: color = p.U16(r) | (uint)p.U16(r + 2) << 16; r += 4; break;
                case 3: y = height == 0 ? 0 : (p.S16(r) << 10) / height; r += 2; break;
                case 4: x = height == 0 ? 0 : (p.S16(r) << 10) / height; r += 2; break;
                case 5:
                {
                    int n = p.S16(r);
                    r += 2;
                    uint page = font == 0 ? 0 : p.FontPage(font, height);
                    uint col = Transform(color, cxs);
                    for (int i = 0; i < n; i++, r += 4)
                    {
                        int idx = p.S16(r), adv = p.S16(r + 2);
                        if (page != 0) Glyph(page, idx, x, y, scale, w, col);
                        if (height != 0) x += (adv << 10) / height;
                    }
                    break;
                }
            }
        }
    }

    /// <summary>A button (kind 3; draw vt+0x0C FUN_0020FF18) in its up state: each 0x28-byte record (count u8 +0x09,
    /// array +0x0C) whose state byte +0x00 has bit 0 (1 up, 2 over, 4 down) draws its character (+0x24, a pointer) with
    /// its matrix (+0x04, six floats) before the instance's and its colour transform (+0x1C) before the instance's.</summary>
    private void DrawButton(uint button, float[] world, List<byte[]> cxs)
    {
        var p = _pack;
        uint recs = p.U32(button + 0x0C);
        for (int i = 0; i < p.U8(button + 9); i++)
        {
            uint r = recs + (uint)(0x28 * i);
            if ((p.U8(r) & 1) == 0 || !_byAddress.TryGetValue(p.U32(r + 0x24), out var c)) continue;
            var w = Mul(world, [p.F32(r + 4), p.F32(r + 8), p.F32(r + 12), p.F32(r + 16), p.F32(r + 20), p.F32(r + 24)]);
            List<byte[]> chain = [p.Bytes(r + 0x1C, 8).ToArray(), .. cxs];
            switch (c.Kind)
            {
                case 1: DrawShape(c.Address, w, chain); break;
                case 2: DrawSprite(c.Address, 0, w, chain, 1); break;
                case 6: DrawText(c.Address, w, chain); break;
                case 7: DrawEditText(c.Address, w, chain); break;
            }
        }
    }

    /// <summary>FUN_00210B10: a character code's glyph index: the 128-byte map at font +0x18 below 0x80, else its position
    /// in the u16 code list +0x10 (count s16 +0x08), else 0.</summary>
    private int GlyphIndex(uint font, int code)
    {
        var p = _pack;
        if (code < 0x80) return p.U8(font + 0x18 + (uint)code);
        uint list = p.U32(font + 0x10);
        for (int i = 0; i < p.S16(font + 8); i++)
            if (p.U16(list + (uint)(2 * i)) == code) return i;
        return 0;
    }

    /// <summary>FUN_00210B70: one UTF-8 code (1 to 3 bytes; other lead bytes give a space).</summary>
    private static int NextCode(byte[] s, ref int i)
    {
        int b = s[i++];
        if (b < 0x80) return b;
        if ((byte)(b + 0x40) < 0x20 && i < s.Length) return (s[i++] & 0x3F) | (b & 0x1F) << 6;
        if ((byte)(b + 0x20) < 0x10 && i + 1 < s.Length) { int c = s[i++], d = s[i++]; return (d & 0x3F) | (b & 0xF) << 12 | (c & 0x3F) << 6; }
        return 0x20;
    }

    /// <summary>Edit text (kind 7; draw vt+0x0C FUN_00210D80) with its initial text (+0x08; the variable +0x0C and the
    /// instance's run-time text need ActionScript): font id u16 +0x18, height u16 +0x1A (scale height / 20480), colour
    /// +0x14, leading s16 +0x12, the width +0x1C and the alignment byte +0x2C (0 left, 1 right, 2 centre, 3 justify), all
    /// in the font's em units. Lines (FUN_00210C18) skip leading spaces and CR (13), break at the last space before the
    /// width is passed (or before the overflowing character) or at CR (13); the first baseline is the font's ascent s16
    /// +0x9A and each line adds ascent + descent (+0x9C) + leading; advances are the font's u16 table +0x14 (800 without
    /// one). Glyphs come from the page of the height (as static text).</summary>
    private void DrawEditText(uint edit, float[] world, List<byte[]> cxs)
    {
        var p = _pack;
        // FUN_002114F0: with u16 +0x10 = 0 the text pointer is the packing tool's empty string (replaced by 0x63FB23).
        uint textPtr = p.U16(edit + 0x10) == 0 ? 0 : p.U32(edit + 8);
        if (textPtr == 0 || !_byId.TryGetValue(p.U16(edit + 0x18), out var fc) || fc.Kind != 5) return;
        uint font = fc.Address;
        var bytes = new List<byte>();
        for (uint a = textPtr; p.U8(a) != 0 && bytes.Count < 4096; a++) bytes.Add(p.U8(a));
        var s = bytes.ToArray();
        int height = p.U16(edit + 0x1A), width = (int)p.U32(edit + 0x1C), align = p.U8(edit + 0x2C);
        float scale = height / 20480f;
        uint page = p.FontPage(font, height), advances = p.U32(font + 0x14);
        int Advance(int g) => advances == 0 ? 800 : p.U16(advances + (uint)(2 * g));
        uint color = Transform(p.U32(edit + 0x14), cxs);
        int ascent = p.S16(font + 0x9A), step = ascent + p.S16(font + 0x9C) + p.S16(edit + 0x12);
        int y = ascent, pos = 0;
        for (int guard = 0; guard < 256 && pos < s.Length && s[pos] != 0; guard++)
        {
            // FUN_00210C18: measure the line.
            int i = pos;
            while (i < s.Length && (s[i] == ' ' || s[i] == '\r')) i++;
            int count = 0, lineW = 0, atSpace = 0, n = 0;
            bool last = false;
            if (i < s.Length && s[i] != '\r')
            {
                int j = i, wsum = 0;
                while (true)
                {
                    int before = wsum;
                    bool space = s[j] == ' ';
                    n++;
                    if (space) { count = n; atSpace = before; }
                    wsum += Advance(GlyphIndex(font, NextCode(s, ref j)));
                    if (width < wsum)
                    {
                        if (atSpace == 0) { count = n - 1; lineW = before; }
                        else lineW = atSpace;
                        break;
                    }
                    if (j >= s.Length || s[j] == '\r') { count = n; lineW = wsum; last = true; break; }
                }
            }
            else last = true;
            if (lineW == 0 && count == 0) break;
            int off = align switch { 1 => width - lineW, 2 => (width - lineW) >> 1, _ => 0 };
            int extra = align == 3 && !last && count > 1 ? (width - lineW) / (count - 1) : 0;
            pos = i;
            int x = 0;
            for (int k = 0; k < count && pos < s.Length; k++)
            {
                int g = GlyphIndex(font, NextCode(s, ref pos));
                if (page != 0) Glyph(page, g, x + off, y, scale, world, color);
                x += Advance(g) + extra;
            }
            y += step;
        }
    }

    private void Glyph(uint page, int idx, int x, int y, float scale, float[] w, uint color)
    {
        var p = _pack;
        uint map = p.U32(page + 0x0C);
        int ti = map == 0 ? 0 : p.U8(map + (uint)idx);
        uint tex = p.U32(p.U32(page) + (uint)(4 * ti));
        if (!_textures.TryGetValue(tex, out var bmp)) _textures[tex] = bmp = p.Texture(tex);
        uint g = p.U32(page + 4) + (uint)(12 * idx);
        float u0 = p.U8(g) / 128f + 1 / 256f, v0 = p.U8(g + 1) / 128f + 1 / 256f;
        float u1 = (p.U8(g) + p.U8(g + 2)) / 128f + 1 / 256f, v1 = (p.U8(g + 1) + p.U8(g + 3)) / 128f + 1 / 256f;
        int l = x + p.S16(g + 4), t = y + p.S16(g + 6), rt = x + p.S16(g + 8), b = y + p.S16(g + 10);
        Vtx V(int vx, int vy, float u, float v) => new() { X = w[0] * vx * scale + w[2] * vy * scale + w[4], Y = w[1] * vx * scale + w[3] * vy * scale + w[5], U = u, V = v, Color = color };
        var a = V(l, t, u0, v0); var bb = V(rt, t, u1, v0); var c = V(rt, b, u1, v1); var d = V(l, b, u0, v1);
        Triangle(a, bb, c, bmp, true);
        Triangle(a, c, d, bmp, true);
    }

    private struct Vtx { public float X, Y, U, V; public uint Color; }

    private Vtx Vertex(short x, short y, uint fill, float[] world, List<byte[]> cxs)
    {
        var p = _pack;
        float px = x * 0.05f, py = y * 0.05f;
        var v = new Vtx { X = world[0] * px + world[2] * py + world[4], Y = world[1] * px + world[3] * py + world[5] };
        uint color = 0xFFFFFFFF;
        if (fill != 0)
        {
            color = p.U32(fill + 4);
            float[] m = [p.F32(fill + 8), p.F32(fill + 12), p.F32(fill + 16), p.F32(fill + 20), p.F32(fill + 24), p.F32(fill + 28)];
            v.U = m[0] * px + m[2] * py + m[4];
            v.V = m[1] * px + m[3] * py + m[5];
            uint g = p.U32(fill + 0x24);
            if (g != 0)
            {
                // The gradient t from its own matrix on the raw twips (FUN_0020F1B8).
                float gx = p.F32(g) * x + p.F32(g + 8) * y + p.F32(g + 16);
                float gy = p.F32(g + 4) * x + p.F32(g + 12) * y + p.F32(g + 20);
                float t = p.U8(g + 0x19) == 0 ? (gx + 16384f) * 0.0077819824f : MathF.Sqrt(Math.Max(0, gx * gx + gy * gy)) / 64.250984f;
                int ti = (int)Math.Clamp(t, 0, 255);
                int stops = p.U8(g + 0x18);
                uint ratios = p.U32(g + 0x1C), colors = p.U32(g + 0x20);
                color = p.U32(colors);
                for (int i = 0; i < stops - 1; i++)
                {
                    int r0 = p.U8(ratios + (uint)i), r1 = p.U8(ratios + (uint)i + 1);
                    if (r0 <= ti && ti <= r1)
                    {
                        uint c0 = p.U32(colors + (uint)(4 * i)), c1 = p.U32(colors + (uint)(4 * i + 4));
                        int span = r1 - r0;
                        if (span == 0) break;
                        color = 0;
                        for (int k = 0; k < 4; k++)
                        {
                            int a = (int)(c0 >> (8 * k)) & 0xFF, b = (int)(c1 >> (8 * k)) & 0xFF;
                            color |= (uint)((a + (b - a) * (ti - r0) / span) & 0xFF) << (8 * k);
                        }
                        break;
                    }
                }
            }
        }
        v.Color = Transform(color, cxs);
        return v;
    }

    private void Fan((short X, short Y)[] pts, uint fill, float[] world, List<byte[]> cxs)
    {
        if (pts.Length < 3) return;
        var vs = pts.Select(q => Vertex(q.X, q.Y, fill, world, cxs)).ToArray();
        FlashBitmap? bmp = null;
        bool clamp = true;
        if (fill != 0)
        {
            uint b = _pack.U32(fill + 0x20);
            if (b != 0 && _byAddress.TryGetValue(b, out var bc) && bc.Kind == 4)
            {
                if (!_bitmaps.TryGetValue(bc.Id, out bmp)) _bitmaps[bc.Id] = bmp = _pack.Bitmap(bc);
                clamp = (_pack.U8(fill) & 1) != 0;
            }
        }
        for (int i = 1; i + 1 < vs.Length; i++) Triangle(vs[0], vs[i], vs[i + 1], bmp, clamp);
    }

    /// <summary>FUN_0020F050: a segment widened by the line width (twips; h = width &gt;&gt; 1 on one side, r = width − h on
    /// the other) across the axis that changes least, drawn as a 6-vertex triangle fan whose ends are capped by a point
    /// on the segment's line pushed out by h at the start and r at the end.</summary>
    private void Segment(int x0, int y0, int x1, int y1, int width, uint color, float[] world)
    {
        int h = width >> 1, r = width - h;
        (int, int)[] pts;
        if (Math.Abs(y1 - y0) < Math.Abs(x1 - x0))
        {
            int end = x1 > x0 ? r : -r, start = x1 > x0 ? -h : h;
            pts = [(x0, y0 - h), (x1, y1 - h), (x1 + end, y1), (x1, y1 + r), (x0, y0 + r), (x0 + start, y0)];
        }
        else
        {
            int start = y1 > y0 ? -h : h, end = y1 > y0 ? r : -r;
            pts = [(x0 - h, y0), (x0, y0 + start), (x0 + r, y0), (x1 + r, y1), (x1, y1 + end), (x1 - h, y1)];
        }
        var vs = pts.Select(q => new Vtx { X = world[0] * q.Item1 * 0.05f + world[2] * q.Item2 * 0.05f + world[4], Y = world[1] * q.Item1 * 0.05f + world[3] * q.Item2 * 0.05f + world[5], Color = color }).ToArray();
        for (int k = 1; k + 1 < vs.Length; k++) Triangle(vs[0], vs[k], vs[k + 1], null, true);
    }

    private void Triangle(Vtx a, Vtx b, Vtx c, FlashBitmap? bmp, bool clamp)
    {
        float area = (b.X - a.X) * (c.Y - a.Y) - (b.Y - a.Y) * (c.X - a.X);
        if (MathF.Abs(area) < 1e-6f) return;
        int x0 = Math.Max(0, (int)MathF.Floor(MathF.Min(a.X, MathF.Min(b.X, c.X)))), x1 = Math.Min(Width - 1, (int)MathF.Ceiling(MathF.Max(a.X, MathF.Max(b.X, c.X))));
        int y0 = Math.Max(0, (int)MathF.Floor(MathF.Min(a.Y, MathF.Min(b.Y, c.Y)))), y1 = Math.Min(Height - 1, (int)MathF.Ceiling(MathF.Max(a.Y, MathF.Max(b.Y, c.Y))));
        for (int y = y0; y <= y1; y++)
        for (int x = x0; x <= x1; x++)
        {
            float px = x + 0.5f, py = y + 0.5f;
            float w0 = ((b.X - px) * (c.Y - py) - (b.Y - py) * (c.X - px)) / area;
            float w1 = ((c.X - px) * (a.Y - py) - (c.Y - py) * (a.X - px)) / area;
            float w2 = 1 - w0 - w1;
            if (w0 < 0 || w1 < 0 || w2 < 0) continue;
            float[] col = new float[4];
            for (int k = 0; k < 4; k++)
                col[k] = (w0 * ((a.Color >> (8 * k)) & 0xFF) + w1 * ((b.Color >> (8 * k)) & 0xFF) + w2 * ((c.Color >> (8 * k)) & 0xFF)) / 255f;
            if (bmp is not null)
            {
                float u = w0 * a.U + w1 * b.U + w2 * c.U, v = w0 * a.V + w1 * b.V + w2 * c.V;
                if (clamp) { u = Math.Clamp(u, 0, 0.99999f); v = Math.Clamp(v, 0, 0.99999f); }
                else { u -= MathF.Floor(u); v -= MathF.Floor(v); }
                int tx = (int)(u * bmp.Width), ty = (int)(v * bmp.Height), t = (ty * bmp.Width + tx) * 4;
                for (int k = 0; k < 4; k++) col[k] *= bmp.Rgba[t + k] / 255f;
            }
            int o = (y * Width + x) * 4;
            float al = col[3] * _alphaMul;
            for (int k = 0; k < 3; k++) Rgba[o + k] = (byte)Math.Clamp(col[k] * 255 * al + Rgba[o + k] * (1 - al), 0, 255);
            Rgba[o + 3] = (byte)Math.Clamp(al * 255 + Rgba[o + 3] * (1 - al), 0, 255);
        }
    }
}
